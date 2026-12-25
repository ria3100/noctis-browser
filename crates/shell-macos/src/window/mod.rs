// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One browser window: tabs, toolbar, sidebar and bottom terminal.

mod ad_blocks;
mod address_bar;
mod address_suggestions;
pub(crate) mod agent_client_settings;
mod agent_prompt_settings;
pub(crate) mod approval_bar;
mod bookmarks;
mod browser_import;
mod chat_column;
mod context_menu;
pub(crate) mod cookie_consent;
mod copy_notice;
mod downloads_button;
pub(crate) mod downloads_page;
pub(crate) mod extension_bridge;
mod extension_settings;
mod extension_store;
mod extension_toolbar;
mod fading_title;
pub(crate) mod favicon;
mod find;
mod focus_return;
mod held_mouse_button;
mod inline_explain;
mod inspector_slot;
mod layout;
mod list_motion;
mod new_tab_page;
mod new_tab_row;
mod page_language;
mod page_web_view;
mod palette;
pub(crate) mod passwords;
mod peek;
pub(crate) mod picture_in_picture;
mod popups;
mod press_drag;
mod reader;
pub(crate) mod recently_closed;
mod recipe_settings;
mod recipes;
mod registry;
pub(crate) mod responsive;
mod screenshot;
pub(crate) mod settings;
mod settings_panes;
mod settings_search;
pub(crate) mod settings_window;
mod sidebar;
mod sidebar_hover;
mod sidebar_order;
mod sidebar_widgets;
pub(crate) mod site_info;
mod site_stacks;
pub(crate) mod site_zoom;
mod snapshot;
mod space_dot;
mod space_order;
mod space_strip;
mod space_swipe;
mod space_switch;
mod spaces;
mod split;
mod split_address;
mod split_sidebar;
mod state;
mod tab_activity;
mod tab_drag;
pub(crate) mod tab_groups;
mod tab_list;
mod tab_menu;
pub(crate) mod tab_sleep;
pub(crate) mod tab_switcher;
mod tabs;
pub(crate) mod terminal_attention;
pub(crate) mod terminal_close;
mod terminal_notify;
mod terminal_settings_rows;
mod terminal_strip;
pub(crate) mod terminals;
mod toolbar;
mod toolbar_button;
mod toolbar_state;
mod translation;
pub(crate) mod user_activity;
mod widget_drag;

pub(crate) use address_bar::HostElidingLabel;
pub(crate) use browser_import::{
    detect_sources, import_everything, open_full_disk_access, source_name,
};
pub(crate) use downloads_page::{
    download_web_view, downloads_changed, forget_hidden_download_view, profile_download_web_view,
    store_download_web_view,
};
pub(crate) use new_tab_page::shortcuts_changed;
pub(crate) use recipes::{
    fill_recipe_menu, open_agent_session, start_scheduler as start_recipe_scheduler,
};
pub(crate) use sidebar::FAVICON_SIZE;
pub(crate) use spaces::spaces_changed;
pub(crate) use terminal_notify::{open_notified_terminal, terminal_command_finished};

/// Whether the tab with `key` is a hidden tab (see [`Tab::hidden`]).
pub(crate) fn is_hidden_tab(key: u64) -> bool {
    all_controllers()
        .iter()
        .any(|c| c.is_tab_hidden(TabId(key)))
}

/// Moves the hidden tab with `key` into the sidebar and selects it.
pub(crate) fn show_hidden_tab(key: u64) {
    let id = TabId(key);
    if let Some(controller) = all_controllers().into_iter().find(|c| c.is_tab_hidden(id)) {
        controller.activate_tab(id);
        if let Some(window) = controller.ivars().window.get() {
            window.makeKeyAndOrderFront(None);
        }
    }
}

/// Updates owed to web view property changes.
#[derive(Clone, Copy, Default)]
struct PageRefresh {
    /// A tab row's content changed.
    tab_list: bool,
    /// A change that can move tab rows (a site group can form or end).
    tab_order: bool,
    active_tab: bool,
}

/// Web view properties shown in the sidebar's tab rows.
const TAB_ROW_KEYS: [&str; 3] = ["title", "loading", "_isPlayingAudio"];
/// Web view properties that can move tab rows.
const TAB_ORDER_KEYS: [&str; 1] = ["URL"];

/// Reinstalls ad/tracker rules in every window's tabs.
pub(crate) fn refresh_content_blocking() {
    for controller in all_controllers() {
        for tab in controller.ivars().tabs.borrow().iter() {
            let scope = space::data_scope(&tab.scope);
            crate::content_blocker::install(&tab.web_view, scope.as_ref());
            if let Some(reader) = reader::reader_view_of(&tab.web_view) {
                crate::content_blocker::install(&reader, scope.as_ref());
            }
        }
        controller.refresh_blocker_button();
    }
}

/// Filter list downloads started or ended: updates the Privacy settings shown.
pub(crate) fn filter_lists_changed() {
    for controller in all_controllers() {
        controller.refresh_settings_pane(settings_window::Pane::Privacy);
    }
}

/// Reloads tabs showing `domain` (without leading www.) in all windows.
pub(crate) fn reload_tabs_on_domain(domain: &str) {
    for controller in all_controllers() {
        for tab in controller.ivars().tabs.borrow().iter() {
            let host = tab
                .web_view
                .url()
                .and_then(|url| url.host())
                .map(|h| h.to_string());
            if host.is_some_and(|h| crate::content_blocker::site_domain(&h) == domain) {
                tab.web_view.reload_page();
            }
        }
    }
}

/// Rebuilds extension toolbar buttons and settings. Deferred because it may be called from a
/// settings switch's action, whose sender view must not be destroyed mid-call.
pub(crate) fn extensions_changed() {
    let block = block2::RcBlock::new(|| {
        for controller in all_controllers() {
            controller.refresh_extension_buttons();
            controller.refresh_extension_settings();
        }
    });
    // SAFETY: The main queue runs the block on the main thread; we are on the main thread too.
    unsafe { objc2_foundation::NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}
pub(crate) use crate::ui::icon_button::IconButton;
pub(crate) use registry::{
    all_controllers, controller_for_view, controller_for_window, front_controller,
    front_normal_controller, register,
};
pub(crate) use settings::{Theme, search_engine};
pub(crate) use tabs::{Activation, AddressText, AgentTab};
pub(crate) use toolbar::toolbar_symbol;
pub(crate) use toolbar_button::toolbar_button;

use crate::cocoa::{NavigationActionExt, WebViewExt, keep_when_closed, select_all_text};
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;

use block2::RcBlock;
use noctis_core::find::Direction;
use noctis_core::tabs::Neighbor;
use noctis_core::zoom;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication,
    NSAutoresizingMaskOptions, NSBackingStoreType, NSBox, NSButton, NSControl,
    NSControlTextEditingDelegate, NSEvent, NSEventModifierFlags, NSImage, NSLayoutConstraint,
    NSMenu, NSMenuDelegate, NSMenuItem, NSModalResponse, NSModalResponseAbort, NSModalResponseOK,
    NSResponder, NSSavePanel, NSSearchFieldDelegate, NSStackView, NSTextField, NSTextFieldDelegate,
    NSTextView, NSToolbar, NSToolbarDelegate, NSToolbarItem, NSToolbarItemValidation, NSView,
    NSVisualEffectView, NSWindow, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility,
    NSWindowToolbarStyle,
};
use objc2_foundation::{
    NSArray, NSError, NSKeyValueObservingOptions, NSNotification, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
    NSURL, NSURLSession,
};
use objc2_web_kit::{
    WKBackForwardListItem, WKDownload, WKMediaCaptureType, WKNavigation, WKNavigationAction,
    WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKNavigationType, WKPermissionDecision, WKSecurityOrigin,
    WKUIDelegate, WKWebExtensionTabChangedProperties, WKWebView, WKWebViewConfiguration,
    WKWindowFeatures,
};
use url::Url;

use crate::app::{open_browser_window, save_all_sessions};
use crate::pdf::write_pdf;
use crate::site_permissions::{self, Answer, Permission};
use crate::space::{DataScope, Scope, SpaceId};
use crate::ui::tokens::radius;
use crate::ui::{self, FlippedView, is_same_object};
use crate::webkit::{blocked_port_of, responds_to, show_blocked_port_page};
use crate::webkit::{
    is_download, is_muted, link_new_tab_disposition, permission_decision, private_configuration,
    set_muted, show_inspector,
};
use crate::window::find::FindMode;
use crate::window::layout::{DEFAULTS_TERMINAL_HEIGHT, TERMINAL_DEFAULT_HEIGHT};
use crate::window::settings::{
    DEFAULTS_SIDEBAR_COMPACT_LEGACY, DEFAULTS_SIDEBAR_HIDDEN, DEFAULTS_SIDEBAR_WIDTH,
};
use crate::window::sidebar::{
    SIDEBAR_COMPACT_WIDTH, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SIDEBAR_WIDTH, TabRow,
};
use crate::window::tab_drag::TabDrag;
use crate::window::tabs::snapshot_tab;
use crate::window::toolbar::{
    ITEM_BACK, ITEM_FORWARD, ITEM_RELOAD, MORE_MENU_GAP, toolbar_identifiers,
};
use crate::{
    downloads, find_bar, library, link_status, menu, notifications, prompts, security, session,
    site_data, space, suggestions, terminal,
};

/// NSUserDefaults key for the last moved/resized window frame, used when no saved window exists.
const DEFAULTS_WINDOW_FRAME: &str = "BrowserWindowFrame";

pub(crate) const INITIAL_WIDTH: f64 = 1200.0;

pub(crate) const INITIAL_HEIGHT: f64 = 800.0;

pub(crate) const OBSERVED_KEYS: [&str; 7] = [
    "title",
    "URL",
    "canGoBack",
    "canGoForward",
    "loading",
    "hasOnlySecureContent",
    // Private property; drives the speaker icon in tab rows.
    "_isPlayingAudio",
];

/// Unique within the app; IDs of closed tabs are never reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct TabId(u64);

thread_local! {
    /// Shared across windows; agents refer to tabs by these IDs.
    static LAST_TAB_ID: Cell<u64> = const { Cell::new(0) };
}

impl TabId {
    fn allocate() -> Self {
        Self(LAST_TAB_ID.with(|last| {
            last.set(last.get() + 1);
            last.get()
        }))
    }

    pub(crate) fn raw(self) -> u64 {
        self.0
    }

    pub(crate) fn tag(self) -> isize {
        isize::try_from(self.0).expect("tab IDs fit in isize")
    }

    /// Returns `None` if the tag is not a tab ID.
    pub(crate) fn from_tag(tag: isize) -> Option<Self> {
        u64::try_from(tag).ok().map(Self)
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent per-tab flags (pinned, password field, open columns, ...)"
)]
pub(crate) struct Tab {
    id: TabId,
    web_view: Retained<WKWebView>,
    favicon: Option<Retained<NSImage>>,
    /// URL of the latest favicon request, so stale responses don't overwrite it.
    favicon_href: Option<String>,
    /// Restored but not yet loaded; loaded on first display.
    pending: Option<session::SavedTab>,
    /// What a restored or woken tab saves until a page of its own commits.
    restoring: Option<Restoring>,
    translation: translation::Translation,
    translation_follow: translation::Follow,
    language_check: page_language::Check,
    ad_record: ad_blocks::Record,
    scope: Scope,
    /// Operated by an agent: kept visible beneath the active tab even when not selected.
    agent_operated: bool,
    /// Opened by an agent without showing it: left out of the sidebar and other tab lists, and
    /// kept after the shown tabs. Activating it shows it.
    hidden: bool,
    responsive: Option<responsive::Emulation>,
    /// Pinned tabs are listed first in their space.
    pinned: bool,
    folder: Option<String>,
    /// Used to put idle tabs to sleep.
    last_active: std::time::Instant,
    /// Shows the key button in the address bar.
    has_password_field: bool,
    /// Shows the blocked pop-ups button in the address bar.
    blocked_popups: Option<popups::BlockedPopups>,
    /// Whether the agent column is open for this tab.
    chat_open: bool,
    /// Saved agent session ID; `None` until the user has chatted.
    chat_session: Option<String>,
}

/// The saved page a tab is loading again (`Tab::restoring`).
pub(crate) struct Restoring {
    url: String,
    title: String,
    state: Option<Retained<objc2_foundation::NSData>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum WindowKind {
    #[default]
    Normal,
    /// Saves no cookies and leaves no history or saved tabs.
    Private,
}

#[derive(Default)]
pub(crate) struct Ivars {
    kind: WindowKind,
    /// UI updates owed to web view property changes, applied together on the next run loop pass
    /// (see `observe_value`).
    page_refresh: Cell<Option<PageRefresh>>,
    window: OnceCell<Retained<NSWindow>>,
    address_bar: OnceCell<Retained<NSTextField>>,
    address_box: OnceCell<Retained<NSBox>>,
    /// Toolbar item content; split in two in Split View.
    address_holder: OnceCell<split_address::AddressHolder>,
    /// Left toolbar buttons; used to keep the Split View address bars from overlapping them.
    navigation_stack: OnceCell<Retained<objc2_app_kit::NSStackView>>,
    bookmark_button: OnceCell<Retained<NSButton>>,
    /// Lock button at the left of the address bar, and the text field's leading constraints
    /// (without / with lock).
    security_button: OnceCell<(
        Retained<NSButton>,
        Retained<NSLayoutConstraint>,
        Retained<NSLayoutConstraint>,
    )>,
    /// Error page navigations, tracked to keep them out of history.
    error_pages: RefCell<Vec<Retained<WKNavigation>>>,
    suggestions: OnceCell<suggestions::SuggestionsPopup>,
    /// Characters the user had typed at the last address bar change, to complete only while typing forward.
    address_typed_len: Cell<usize>,
    /// Generations of address bar typing, to discard late search suggestions.
    suggestion_rounds: RefCell<address_suggestions::SuggestionRounds>,
    toolbar: OnceCell<Retained<NSToolbar>>,
    /// Blur showing the desktop behind the toolbar.
    toolbar_backdrop: OnceCell<Retained<NSVisualEffectView>>,
    sidebar: OnceCell<Retained<NSVisualEffectView>>,
    tab_list: OnceCell<Retained<NSStackView>>,
    /// Document view of the tab list; also hosts the drag image of a dragged row.
    tab_list_document: OnceCell<Retained<FlippedView>>,
    /// The tab list's leading and trailing constraints, shifted to move it sideways.
    tab_list_edges: OnceCell<[Retained<NSLayoutConstraint>; 2]>,
    /// The New Tab row at the top of a private window's sidebar.
    private_new_tab_row: OnceCell<new_tab_row::NewTabRow>,
    /// Keeps row backgrounds under the pointer right while the tab list scrolls.
    tab_list_scroll_observer: OnceCell<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    /// Each listed space's New Tab row, below its tabs.
    new_tab_rows: RefCell<Vec<new_tab_row::NewTabRow>>,
    /// Same order as `tabs`; rows are created or removed as needed.
    tab_rows: RefCell<Vec<TabRow>>,
    tab_drag: RefCell<Option<TabDrag>>,
    hovered_tab: Cell<Option<TabId>>,
    sidebar_hidden: Cell<bool>,
    /// Favicon-only narrow sidebar, toggled by dragging its right edge.
    sidebar_compact: Cell<bool>,
    sidebar_width: Cell<f64>,
    sidebar_divider: OnceCell<Retained<NSView>>,
    chat_panel: OnceCell<Retained<crate::chat::ChatPanel>>,
    /// Overlaid on tabs that have loaded nothing.
    new_tab_page: OnceCell<Retained<new_tab_page::NewTabPage>>,
    responsive_bar: OnceCell<responsive::Bar>,
    palette: OnceCell<Retained<palette::Palette>>,
    /// Ad-block and translation button inside the address bar.
    blocker_button: OnceCell<Retained<NSButton>>,
    translate_button: OnceCell<Retained<NSButton>>,
    password_button: OnceCell<Retained<NSButton>>,
    popup_button: OnceCell<Retained<NSButton>>,
    /// Shown on Chrome Web Store extension pages.
    store_button: OnceCell<Retained<NSButton>>,
    extensions_stack: OnceCell<Retained<NSStackView>>,
    extensions_button: OnceCell<Retained<NSButton>>,
    /// Hidden when there are no extensions.
    extensions_item: OnceCell<Retained<NSToolbarItem>>,
    extension_buttons: RefCell<Vec<(String, Retained<NSButton>)>>,
    /// Extension IDs referenced by button/menu tags, in order of extensions enabled in the current space.
    extension_ids: RefCell<Vec<String>>,
    chat_button: OnceCell<Retained<IconButton>>,
    /// Hidden while there are no recent downloads.
    downloads_item: OnceCell<Retained<NSToolbarItem>>,
    downloads_button: OnceCell<Retained<IconButton>>,
    downloads_ring: OnceCell<Retained<downloads_button::DownloadRing>>,
    /// The open downloads popover and its content.
    downloads_panel: RefCell<Option<(Retained<objc2_app_kit::NSPopover>, Retained<NSStackView>)>>,
    /// The (left, right) tabs in Split View.
    split: Cell<Option<(TabId, TabId)>>,
    /// Background and border drawn behind the two Split View rows in the sidebar.
    split_group: OnceCell<Retained<NSBox>>,
    /// Recreated when the pair changes.
    split_group_constraints: RefCell<Vec<Retained<NSLayoutConstraint>>>,
    /// In Split View this may be the inactive side.
    new_tab_page_tab: Cell<Option<TabId>>,
    split_divider: OnceCell<Retained<NSView>>,
    /// Fraction of the width taken by the left pane (0-1).
    split_ratio: Cell<f64>,
    split_drag: Cell<split::SplitDrag>,
    peek: RefCell<Option<peek::Peek>>,
    /// The link the context menu was last opened on.
    context_link: RefCell<Option<context_menu::ContextLink>>,
    /// Popover shown next to selected text, with the selected text.
    inline_explanation: RefCell<Option<(Retained<objc2_app_kit::NSPopover>, String)>>,
    folder_headers: RefCell<Vec<tab_groups::FolderHeader>>,
    site_stacks: RefCell<site_stacks::SiteStacks>,
    chat_divider: OnceCell<Retained<NSView>>,
    chat_visible: Cell<bool>,
    /// The focus before the user opened the agent column.
    chat_focus: RefCell<Option<focus_return::FocusReturn>>,
    chat_width: Cell<f64>,
    sidebar_widgets: OnceCell<sidebar_widgets::SidebarWidgets>,
    settings_visible: Cell<bool>,
    settings_focus: RefCell<Option<focus_return::FocusReturn>>,
    settings_ui: OnceCell<settings_window::SettingsUi>,
    zoom_label: OnceCell<Retained<NSTextField>>,
    /// Completion handlers run on the main thread.
    favicon_session: OnceCell<Retained<NSURLSession>>,
    /// Area holding the web views, right of the sidebar; its top extends under the toolbar.
    container: OnceCell<Retained<NSView>>,
    frame_backdrop: OnceCell<Retained<NSVisualEffectView>>,
    /// Shared by private-window tabs; normal windows use per-profile configurations.
    configuration: OnceCell<Retained<WKWebViewConfiguration>>,
    tabs: RefCell<tab_list::TabList>,
    /// Closed tabs (newest last) with their former index; reopened with Cmd-Shift-T.
    closed_tabs: RefCell<Vec<recently_closed::ClosedTab>>,
    /// Private windows: sites the user chose to open over `http` (by `https_only::http_origin`).
    http_allowed: RefCell<Vec<String>>,
    /// Sheets currently shown (e.g. page dialogs), retained until closed.
    sheets: RefCell<Vec<Retained<NSWindow>>>,
    terminal_panel: OnceCell<Retained<NSView>>,
    /// Terminal currently in the bottom panel.
    terminal_view: RefCell<Option<Retained<terminal::TerminalView>>>,
    terminal_visible: Cell<bool>,
    terminal_height: Cell<f64>,
    /// Strip switching between the current space's terminals.
    terminal_strip: OnceCell<Retained<objc2_app_kit::NSStackView>>,
    terminals: RefCell<std::collections::HashMap<SpaceId, terminals::Terminals>>,
    find_bar: OnceCell<find_bar::FindBar>,
    state: state::WindowState,
    snapshots: snapshot::Sequence,
    /// What the tab list last drew.
    sidebar_shown: RefCell<Option<sidebar::SidebarShown>>,
    /// What the window title and the address bar's buttons last showed.
    toolbar_shown: RefCell<Option<toolbar_state::ToolbarShown>>,
    /// What the address suggestions last showed.
    suggestions_shown: RefCell<Option<address_suggestions::SuggestionsSnapshot>>,
    approval_bar: OnceCell<approval_bar::ApprovalBar>,
    copy_notice: OnceCell<copy_notice::CopyNotice>,
    /// Incremented per notice so an earlier timer does not hide a later one.
    copy_notice_generation: Cell<u64>,
    link_status: OnceCell<link_status::LinkStatus>,
    space_headers: RefCell<Vec<spaces::SpaceHeader>>,
    /// The value shown under the space for external agents in Settings, and the line for each choice.
    connect_lines: RefCell<Option<(Retained<NSTextField>, Vec<String>)>>,
    /// The new tab page opened for an empty space, closed if the space is left unused.
    auto_tab: Cell<Option<TabId>>,
    space_strip: OnceCell<space_strip::SpaceStrip>,
    space_swipe: space_swipe::SpaceSwipe,
    list_motion: RefCell<Option<list_motion::ListMotion>>,
    /// What the tab list showed when last laid out, and where lists were scrolled to (not saved).
    list_key: RefCell<Option<sidebar_order::ListKey>>,
    list_positions: RefCell<std::collections::HashMap<sidebar_order::ListKey, f64>>,
    /// Incremented per translation, to discard results for pages that changed meanwhile.
    translation_generation: Cell<u64>,
    /// Selected match (1-based) and match count.
    find_result: Cell<find::FindResult>,
    find_case_sensitive: Cell<bool>,
    /// Incremented when the query changes, to discard results for old queries.
    find_generation: Cell<u64>,
    /// Web views loading the blocked-port error page, which has the same URL and must be let through.
    blocked_port_pages: RefCell<Vec<Retained<WKWebView>>>,
    /// Page dialogs of tabs not shown, waiting for their tab (`present_held_dialogs`).
    pub(crate) held_dialogs: RefCell<Vec<crate::prompts::HeldDialog>>,
}

define_class!(
    /// Window that matches Cmd-key events against menu shortcuts before the page.
    ///
    /// By default the key view (WKWebView) gets them first, and a page that handles the key would
    /// swallow Cmd-T or Cmd-W.
    #[unsafe(super(NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWindow"]
    pub(crate) struct BrowserWindow;

    impl BrowserWindow {
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let handled_by_menu = event.modifierFlags().contains(NSEventModifierFlags::Command)
                && NSApplication::sharedApplication(self.mtm())
                    .mainMenu()
                    .is_some_and(|menu| menu.performKeyEquivalent(event));
            // SAFETY: Calls NSWindow's performKeyEquivalent: with the same argument; returns BOOL.
            handled_by_menu || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }

        /// A user click or keystroke on a page stops the agent operating that tab, before WebKit
        /// receives the event (agent-specific settings are removed first).
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            self.notify_user_interaction(event);
            let closed_peek = controller_for_window(self)
                .is_some_and(|controller| controller.close_peek_on_escape(event));
            if !closed_peek {
                // SAFETY: Calls NSWindow's sendEvent: with the same argument.
                unsafe {
                    let _: () = msg_send![super(self), sendEvent: event];
                }
            }
        }
    }
);

impl BrowserWindow {
    fn notify_user_interaction(&self, event: &NSEvent) {
        use objc2_app_kit::NSEventType;
        let target: Option<Retained<NSView>> = match event.r#type() {
            NSEventType::LeftMouseDown
            | NSEventType::RightMouseDown
            | NSEventType::OtherMouseDown => self
                .contentView()
                .and_then(|content| content.hitTest(event.locationInWindow())),
            NSEventType::KeyDown
                if !event
                    .modifierFlags()
                    .contains(NSEventModifierFlags::Command) =>
            {
                self.firstResponder()
                    .and_then(|responder| responder.downcast::<NSView>().ok())
            }
            _ => None,
        };
        let Some(mut view) = target else { return };
        // Walk up from the clicked view to find the WKWebView.
        let web_view = loop {
            if let Ok(web_view) = view.clone().downcast::<WKWebView>() {
                break web_view;
            }
            // SAFETY: Only reads the superview.
            match unsafe { view.superview() } {
                Some(parent) => view = parent,
                None => return,
            }
        };
        if let Some(controller) = controller_for_window(self)
            && let Some(tab) = controller.tab_of(&web_view)
        {
            crate::agent::user_interacted(tab.raw());
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWindowController"]
    #[ivars = Ivars]
    pub(crate) struct WindowController;

    unsafe impl NSObjectProtocol for WindowController {}

    unsafe impl NSWindowDelegate for WindowController {
        /// Saves the frame when a live resize ends.
        #[unsafe(method(windowDidEndLiveResize:))]
        fn window_did_end_live_resize(&self, _notification: &NSNotification) {
            self.remember_frame();
        }

        /// Saves here for non-live changes (e.g. zoom button); live resizes save when they end.
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            if self.ivars().window.get().is_some_and(|w| !w.inLiveResize()) {
                self.remember_frame();
            }
        }

        #[unsafe(method(windowDidMove:))]
        fn window_did_move(&self, _notification: &NSNotification) {
            self.remember_frame();
        }

        /// Cleans up tabs and removes the window from the saved session.
        /// Asks first when a terminal of the window runs a program.
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> bool {
            self.private_downloads_may_close() && self.window_may_close()
        }

        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.window_closed();
        }

        /// Switches toolbar/sidebar background intensity.
        #[unsafe(method(windowDidBecomeMain:))]
        fn window_did_become_main(&self, _notification: &NSNotification) {
            self.refresh_chrome_backdrop();
        }

        #[unsafe(method(windowDidResignMain:))]
        fn window_did_resign_main(&self, _notification: &NSNotification) {
            self.refresh_chrome_backdrop();
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            self.refresh_chrome_backdrop();
            self.refresh_sidebar_hover();
            self.clear_watched_attention();
            self.note_space_seen();
            Self::notify_extension_window(&self.retain(), extension_bridge::WindowEvent::Focused);
        }

        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.refresh_chrome_backdrop();
            self.refresh_sidebar_hover();
        }
    }

    unsafe impl NSToolbarDelegate for WindowController {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn toolbar_item(
            &self,
            _toolbar: &NSToolbar,
            identifier: &NSString,
            _will_be_inserted: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.make_toolbar_item(identifier)
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn toolbar_default_items(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar_identifiers(!self.is_private())
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn toolbar_allowed_items(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar_identifiers(!self.is_private())
        }
    }

    unsafe impl NSMenuDelegate for WindowController {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            if menu::is_bookmarks_menu(menu) {
                self.rebuild_bookmarks_menu(menu);
            } else {
                self.refresh_zoom_label();
                menu::hide_terminal_items(menu, !settings::terminal_enabled());
            }
        }
    }

    unsafe impl NSControlTextEditingDelegate for WindowController {
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, notification: &NSNotification) {
            if let Some(control) = notification
                .object()
                .and_then(|o| o.downcast::<NSControl>().ok())
            {
                if self.is_address_bar(&control) {
                    self.update_suggestions();
                } else {
                    spaces::editor_text_changed(&control);
                }
            }
        }

        #[unsafe(method(controlTextDidEndEditing:))]
        fn control_text_did_end_editing(&self, notification: &NSNotification) {
            if let Some(control) = notification
                .object()
                .and_then(|o| o.downcast::<NSControl>().ok())
                && self.is_address_bar(&control)
            {
                self.hide_suggestions();
                // After Return's action or a suggestion's load has run, so it shows their address.
                let this = self.retain();
                crate::cocoa::after(0.0, move || this.show_page_address());
            }
        }

        /// Find bar: Enter (Shift for previous) and Esc. Address bar: Up/Down select a
        /// suggestion, Esc closes the suggestions.
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_do_command(
            &self,
            control: &NSControl,
            text_view: &NSTextView,
            command: Sel,
        ) -> bool {
            if self.is_address_bar(control) {
                self.address_bar_command(text_view, command)
            } else if self.is_settings_search_field(control) {
                let newline = command == sel!(insertNewline:);
                if let Some(field) = control.downcast_ref::<objc2_app_kit::NSSearchField>().filter(|_| newline) {
                    self.open_first_settings_search_result(field);
                }
                newline
            } else if !self.is_find_field(control) {
                // Other fields (sheets' name and key) keep the default: Return and Esc reach the
                // window's buttons.
                false
            } else if command == sel!(insertNewline:) {
                let shift = NSApplication::sharedApplication(self.mtm())
                    .currentEvent()
                    .is_some_and(|e| e.modifierFlags().contains(NSEventModifierFlags::Shift));
                self.find(
                    if shift { Direction::Backward } else { Direction::Forward },
                    FindMode::Next,
                );
                true
            } else if command == sel!(cancelOperation:) {
                self.close_find_bar();
                true
            } else {
                false
            }
        }
    }

    unsafe impl NSTextFieldDelegate for WindowController {}
    unsafe impl NSSearchFieldDelegate for WindowController {}

    unsafe impl NSToolbarItemValidation for WindowController {
        /// Items without a button (the address bar) are always enabled; button state comes from
        /// toolbar_button_state, queried by ButtonToolbarItem.
        #[unsafe(method(validateToolbarItem:))]
        fn validate_toolbar_item(&self, _item: &NSToolbarItem) -> bool {
            true
        }
    }

    unsafe impl WKNavigationDelegate for WindowController {
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional_navigation(
            &self,
            web_view: &WKWebView,
            navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            crate::page_url::did_fail(web_view, navigation);
            self.page_url_settled(web_view);
            tabs::restore_background(web_view);
            if let Some(navigation) = crate::https_only::show_failure(web_view, error) {
                self.remember_error_page(Some(navigation));
            } else {
                self.show_error_page(web_view, error);
            }
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            tabs::restore_background(web_view);
            self.show_error_page(web_view, error);
        }

        /// Downloads when the page requests it (e.g. a link's download attribute).
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy_for_navigation_action(
            &self,
            web_view: &WKWebView,
            navigation_action: &WKNavigationAction,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            if navigation_action.targets_main_frame()
                && let Some(tab) = self.tab_of(web_view)
            {
                // SAFETY: No-argument getter.
                let kind = unsafe { navigation_action.navigationType() };
                self.ad_navigation_started(tab, kind == WKNavigationType::BackForward);
            }
            // "Show anyway" on a certificate error page.
            let is_proceed = navigation_action.request_url()
                .and_then(|url| url.scheme())
                .is_some_and(|scheme| scheme.to_string() == security::PROCEED_SCHEME);
            // An agent operating the tab can't choose it, and the user confirms it in a sheet.
            if is_proceed {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                if !self.is_agent_operated(web_view)
                    && let Some(request) = security::proceed_request(web_view, navigation_action)
                {
                    self.confirm_certificate_exception(web_view, request);
                }
                return;
            }
            // The HTTPS-only warning page's own URL.
            match crate::https_only::warning_navigation(web_view, navigation_action) {
                None => {}
                Some(crate::https_only::WarningNavigation::Allow) => {
                    decision_handler.call((WKNavigationActionPolicy::Allow,));
                    return;
                }
                Some(crate::https_only::WarningNavigation::Cancel) => {
                    decision_handler.call((WKNavigationActionPolicy::Cancel,));
                    return;
                }
                Some(crate::https_only::WarningNavigation::Load(url)) => {
                    decision_handler.call((WKNavigationActionPolicy::Cancel,));
                    web_view.load_url(&url);
                    return;
                }
            }
            // "Continue with HTTP" on the HTTPS-only warning page.
            // An agent operating the tab can't choose it.
            if navigation_action.request_url().is_some_and(|url| crate::https_only::is_continue(&url)) {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                if !self.is_agent_operated(web_view) {
                    crate::https_only::continue_http(web_view, navigation_action, |origin| {
                        self.allow_http(web_view, origin);
                    });
                }
                return;
            }
            // App pages load only as the top page, never inside another page's frame, and web pages
            // can't open them.
            let is_app_page = navigation_action.request_url()
                .and_then(|url| url.scheme())
                .is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case(downloads_page::SCHEME));
            if is_app_page
                && (!navigation_action.targets_main_frame()
                    || !downloads_page::may_open_app_page(web_view, navigation_action))
            {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                return;
            }
            // Shift-clicked links open in the link preview.
            if crate::webkit::is_peek_click(navigation_action) && navigation_action.request_url().is_some() {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                self.show_peek(&navigation_action.url_request());
                return;
            }
            // Cmd-click and middle-click open a new tab (in front if Shift is also held).
            if let Some(activation) = link_new_tab_disposition(navigation_action) {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                let request = navigation_action.url_request();
                let scope = self.scope_of(web_view);
                let configuration = self.configuration_for(&scope);
                let web_view = self.insert_tab_after_active(scope, &configuration, activation);
                web_view.load_request(&request);
                return;
            }
            match crate::https_only::decide(web_view, navigation_action, |origin| self.is_http_allowed(web_view, origin)) {
                crate::https_only::Decision::Allow => {}
                crate::https_only::Decision::Upgrade(url) => {
                    decision_handler.call((WKNavigationActionPolicy::Cancel,));
                    let request = crate::https_only::upgraded_request(navigation_action, &url);
                    let navigation = web_view.load_request(&request);
                    if let Some(from) = navigation_action.request_url() {
                        crate::page_url::replaced(web_view, &from, &url, navigation.as_deref());
                    }
                    return;
                }
                crate::https_only::Decision::Warn(url, kind) => {
                    decision_handler.call((WKNavigationActionPolicy::Cancel,));
                    self.remember_error_page(crate::https_only::show_warning(web_view, &url, kind));
                    return;
                }
            }
            // WebKit silently drops loads to blocked ports, so detect them up front and show an
            // error page. Subframes are left to WebKit.
            if let Some((url, port)) = blocked_port_of(navigation_action) {
                let mut pages = self.ivars().blocked_port_pages.borrow_mut();
                if let Some(index) = pages.iter().position(|w| is_same_object(&**w, web_view)) {
                    // Our own error page load.
                    pages.swap_remove(index);
                    drop(pages);
                    decision_handler.call((WKNavigationActionPolicy::Allow,));
                } else {
                    pages.push(web_view.retain());
                    drop(pages);
                    decision_handler.call((WKNavigationActionPolicy::Cancel,));
                    self.remember_error_page(Some(show_blocked_port_page(web_view, &url, port)));
                }
                return;
            }
            let policy = if navigation_action.should_perform_download() {
                WKNavigationActionPolicy::Download
            } else {
                WKNavigationActionPolicy::Allow
            };
            decision_handler.call((policy,));
        }

        /// Downloads responses that can't be displayed or are sent as attachments.
        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_policy_for_navigation_response(
            &self,
            _web_view: &WKWebView,
            navigation_response: &WKNavigationResponse,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            let policy = if is_download(navigation_response) {
                WKNavigationResponsePolicy::Download
            } else {
                WKNavigationResponsePolicy::Allow
            };
            decision_handler.call((policy,));
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn navigation_action_did_become_download(
            &self,
            web_view: &WKWebView,
            _navigation_action: &WKNavigationAction,
            download: &WKDownload,
        ) {
            crate::page_url::forget_request(web_view);
            self.page_url_settled(web_view);
            downloads::manager(self.mtm()).start(download, self.is_private(), self.download_scope(web_view));
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn navigation_response_did_become_download(
            &self,
            web_view: &WKWebView,
            _navigation_response: &WKNavigationResponse,
            download: &WKDownload,
        ) {
            crate::page_url::forget_request(web_view);
            self.page_url_settled(web_view);
            downloads::manager(self.mtm()).start(download, self.is_private(), self.download_scope(web_view));
        }

        /// Login requests such as HTTP Basic auth.
        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn did_receive_authentication_challenge(
            &self,
            web_view: &WKWebView,
            challenge: &objc2_foundation::NSURLAuthenticationChallenge,
            completion_handler: &block2::DynBlock<
                dyn Fn(
                    objc2_foundation::NSURLSessionAuthChallengeDisposition,
                    *mut objc2_foundation::NSURLCredential,
                ),
            >,
        ) {
            // Keep using the certificate for sites the user chose to proceed to despite an error.
            if let Some(credential) = security::server_trust_credential(web_view, challenge) {
                completion_handler.call((
                    objc2_foundation::NSURLSessionAuthChallengeDisposition::UseCredential,
                    Retained::as_ptr(&credential).cast_mut(),
                ));
                return;
            }
            self.present_authentication(web_view, challenge, completion_handler.copy());
        }

        /// Clears the previous page's translation state and cached translations; a tab that keeps
        /// translating translates the new page when it finishes loading.
        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit_navigation(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>) {
            security::navigation_changed(web_view, navigation);
            self.cancel_held_dialogs(web_view);
            crate::prompts::forget_page_dialogs(web_view);
            crate::page_url::did_commit(web_view);
            crate::agent::page_committed(web_view);
            self.forget_restoring_on_commit(web_view, navigation);
            reader::page_committed_for_reader(web_view);
            self.page_url_settled(web_view);
            crate::swipe::notify(web_view, &crate::swipe::Event::Committed);
            crate::https_only::committed(web_view, navigation);
            self.favicon_page_committed(web_view);
            if let Some(tab) = self.tab_of(web_view) {
                self.set_translation(tab, translation::Translation::Original);
                self.forget_translated_page(tab);
                self.forget_page_language(tab);
                self.ad_page_committed(tab, web_view);
                crate::agent::translate::forget_page(tab.raw());
                self.set_has_password_field(tab, false);
                self.clear_blocked_popups(tab);
            }
            self.apply_site_zoom(web_view);
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn did_start_provisional_navigation(
            &self,
            web_view: &WKWebView,
            navigation: Option<&WKNavigation>,
        ) {
            security::navigation_changed(web_view, navigation);
            self.cancel_held_dialogs(web_view);
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish_navigation(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>) {
            crate::swipe::notify(web_view, &crate::swipe::Event::Finished);
            tabs::restore_background(web_view);
            if let Some(tab) = self.tab_of(web_view) {
                self.continue_translation(tab);
                self.check_page_language(tab);
            }
            self.focus_page_if_nothing_focused(web_view);
            self.fetch_favicon(web_view);
            self.check_password_field(web_view);
            self.reject_cookie_consent(web_view);
            let is_error_page = navigation.is_some_and(|navigation| {
                let mut pages = self.ivars().error_pages.borrow_mut();
                let found = pages.iter().position(|n| std::ptr::eq(&raw const **n, navigation));
                found.map(|i| pages.swap_remove(i)).is_some()
            });
            // Error pages, app pages and private windows are not recorded in history.
            if !is_error_page
                && self.is_recording_history()
                && let Some(url) = web_view.url().and_then(|u| u.absoluteString())
                && !url.to_string().starts_with(downloads_page::SCHEME) {
                let title = web_view.page_title().map_or_default(|t| t.to_string());
                if let Some(DataScope::Profile(profile)) = self.data_scope_of(web_view) {
                    library::record_visit(&profile, &url.to_string(), &title);
                }
            }
            save_all_sessions();
        }

        /// Reloads the tab when its web content process crashes.
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, web_view: &WKWebView) {
            self.web_content_crashed(web_view);
        }
    }

    unsafe impl WKUIDelegate for WindowController {
        /// target=_blank and window.open: create a WKWebView with the given configuration as a new tab.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            web_view: &WKWebView,
            configuration: &WKWebViewConfiguration,
            navigation_action: &WKNavigationAction,
            _window_features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            // Cmd-click / middle-click opens in the background. The tab joins the opener's space
            // (and uses the opener's configuration).
            let activation =
                link_new_tab_disposition(navigation_action).unwrap_or(Activation::Foreground);
            match self.window_for_context_link(web_view, navigation_action) {
                Some((context_menu::LinkTarget::Preview, url)) => {
                    self.peek_for_new_window(web_view, configuration, &url)
                }
                // Opened in the background, as with Cmd-click.
                Some((context_menu::LinkTarget::Tab, _)) => {
                    Some(self.new_tab_for_window(web_view, configuration, navigation_action, Activation::Background))
                }
                None => self.allows_popup(web_view, navigation_action).then(|| {
                    self.new_tab_for_window(web_view, configuration, navigation_action, activation)
                }),
            }
        }

        #[unsafe(method(webViewDidClose:))]
        fn web_view_did_close(&self, web_view: &WKWebView) {
            if let Some(tab) = self.tab_of(web_view) {
                self.close_tab_by_id(tab);
            }
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn run_alert(
            &self,
            web_view: &WKWebView,
            message: &NSString,
            frame: &objc2_web_kit::WKFrameInfo,
            completion_handler: &block2::DynBlock<dyn Fn()>,
        ) {
            let dialog = crate::prompts::PageDialog::Alert(completion_handler.copy());
            self.page_dialog(web_view, frame, message, dialog);
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn run_confirm(
            &self,
            web_view: &WKWebView,
            message: &NSString,
            frame: &objc2_web_kit::WKFrameInfo,
            completion_handler: &block2::DynBlock<dyn Fn(objc2::runtime::Bool)>,
        ) {
            let dialog = crate::prompts::PageDialog::Confirm(completion_handler.copy());
            self.page_dialog(web_view, frame, message, dialog);
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn run_text_input(
            &self,
            web_view: &WKWebView,
            prompt: &NSString,
            default_text: Option<&NSString>,
            frame: &objc2_web_kit::WKFrameInfo,
            completion_handler: &block2::DynBlock<dyn Fn(*mut NSString)>,
        ) {
            let dialog = crate::prompts::PageDialog::Prompt {
                default_text: default_text.map(|t| NSString::from_str(&t.to_string())),
                done: completion_handler.copy(),
            };
            self.page_dialog(web_view, frame, prompt, dialog);
        }

        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn request_media_capture_permission(
            &self,
            web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            _frame: &objc2_web_kit::WKFrameInfo,
            capture_type: WKMediaCaptureType,
            decision_handler: &block2::DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            let (what, permissions): (String, &[Permission]) = match capture_type {
                WKMediaCaptureType::Camera => (tr!("window-permission-camera"), &[Permission::Camera]),
                WKMediaCaptureType::Microphone => (tr!("window-permission-microphone"), &[Permission::Microphone]),
                _ => (tr!("window-permission-camera-and-microphone"), &[Permission::Camera, Permission::Microphone]),
            };
            let done = decision_handler.copy();
            self.ask_site_permission(web_view, origin, &what, permissions, move |granted| {
                done.call((permission_decision(granted),));
            });
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn run_open_panel(
            &self,
            _web_view: &WKWebView,
            parameters: &objc2_web_kit::WKOpenPanelParameters,
            _frame: &objc2_web_kit::WKFrameInfo,
            completion_handler: &block2::DynBlock<dyn Fn(*mut objc2_foundation::NSArray<NSURL>)>,
        ) {
            self.present_open_panel(parameters, completion_handler.copy());
        }
    }

    impl WindowController {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            key_path: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            let Some(object) = object else { return };
            if self.ivars().window.get().is_some_and(|w| {
                is_same_object(&**w, object)
            }) {
                self.layout_content();
                return;
            }
            let tab = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| is_same_object(&*t.web_view, object))
                .map(|t| (t.id, t.web_view.clone()));
            if let Some((tab, web_view)) = tab {
                let changed = match key_path.map(std::string::ToString::to_string).as_deref() {
                    Some("title") => WKWebExtensionTabChangedProperties::Title,
                    Some("URL") => WKWebExtensionTabChangedProperties::URL,
                    Some("loading") => WKWebExtensionTabChangedProperties::Loading,
                    _ => WKWebExtensionTabChangedProperties::None,
                };
                if changed == WKWebExtensionTabChangedProperties::URL {
                    crate::swipe::notify(&web_view, &crate::swipe::Event::UrlChanged);
                    reader::page_url_changed_for_reader(&web_view);
                    self.page_url_changed_for_translation(tab, &web_view);
                    self.page_url_changed_for_language(tab, &web_view);
                }
                if changed != WKWebExtensionTabChangedProperties::None {
                    self.notify_extension_tab_changed(&web_view, changed);
                }
                // Title changed after load (e.g. SPAs); update the history entry.
                if key_path.is_some_and(|k| k.to_string() == "title")
                    && self.is_recording_history()
                    && let Some(url) = web_view.url().and_then(|u| u.absoluteString())
                    && let Some(title) = web_view.page_title()
                    && let Some(DataScope::Profile(profile)) = self.data_scope_of(&web_view)
                {
                    library::update_title(&profile, &url.to_string(), &title.to_string());
                }
                // Rebuilding the sidebar and toolbar is slow and a navigation changes several
                // properties at once (e.g. during a swipe back), so do it once, after the burst.
                let key = key_path.map(std::string::ToString::to_string);
                let owed = PageRefresh {
                    tab_list: key.as_deref().is_some_and(|k| TAB_ROW_KEYS.contains(&k)),
                    tab_order: key.as_deref().is_some_and(|k| TAB_ORDER_KEYS.contains(&k)),
                    active_tab: self.active_tab() == Some(tab),
                };
                self.schedule_page_refresh(owed);
            }
        }

        /// Private `WKNavigationDelegatePrivate` method: the page changed its URL without loading
        /// another document (history API, fragment).
        #[unsafe(method(_webView:navigation:didSameDocumentNavigation:))]
        fn did_same_document_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            _kind: isize,
        ) {
            crate::page_url::did_same_document(web_view);
            self.page_url_settled(web_view);
        }

        #[unsafe(method(applyPageRefresh))]
        fn apply_page_refresh(&self) {
            let Some(owed) = self.ivars().page_refresh.take() else {
                return;
            };
            if let Some(toolbar) = self.ivars().toolbar.get() {
                toolbar.validateVisibleItems();
            }
            if owed.tab_order {
                self.refresh_tab_list();
            } else if owed.tab_list {
                self.refresh_tab_rows();
            }
            if owed.active_tab {
                self.refresh_active_tab_info(AddressText::KeepWhileEditing);
            }
        }

        /// Geolocation requests. Private WKUIDelegatePrivate method; without it WebKit always denies.
        #[unsafe(method(_webView:requestGeolocationPermissionForFrame:decisionHandler:))]
        fn request_geolocation_permission(
            &self,
            web_view: &WKWebView,
            frame: &objc2_web_kit::WKFrameInfo,
            decision_handler: &block2::DynBlock<dyn Fn(objc2::runtime::Bool)>,
        ) {
            let frame = prompts::forwarding_target(frame, sel!(securityOrigin));
            // SAFETY: Called on the WKFrameInfo obtained via forwarding_target, which responds to securityOrigin.
            let origin = unsafe { frame.securityOrigin() };
            let done = decision_handler.copy();
            self.ask_site_permission(web_view, &origin, &tr!("window-permission-location"), &[Permission::Geolocation], move |granted| {
                done.call((objc2::runtime::Bool::new(granted),));
            });
        }

        #[unsafe(method(_webView:requestNotificationPermissionForSecurityOrigin:decisionHandler:))]
        fn request_notification_permission(
            &self,
            web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            decision_handler: &block2::DynBlock<dyn Fn(objc2::runtime::Bool)>,
        ) {
            let done = decision_handler.copy();
            let profile = self
                .data_scope_of(web_view)
                .as_ref()
                .and_then(DataScope::profile)
                .cloned();
            let Some(profile) = profile.filter(|_| notifications::available()) else {
                // Deny without asking in private windows and when notifications can't be shown
                // (not launched from the .app).
                done.call((objc2::runtime::Bool::NO,));
                return;
            };
            let key = site_permissions::origin_key(origin);
            // Notification permission is looked up by origin when a notification is shown, so an
            // origin without a host, whose decision is not stored, cannot be given it.
            if !site_permissions::is_rememberable(&key) {
                done.call((objc2::runtime::Bool::NO,));
                return;
            }
            site_permissions::touch(&profile, &key);
            let saved = [site_permissions::get(&profile, Permission::Notifications, &key)];
            let denied_by_default = site_permissions::deny_by_default(Permission::Notifications);
            match site_permissions::answer(Some(&saved), denied_by_default) {
                Answer::Allow => done.call((objc2::runtime::Bool::YES,)),
                Answer::Deny => done.call((objc2::runtime::Bool::NO,)),
                Answer::Ask => self.present_notification_permission(origin, move |allowed| {
                    notifications::set_permission(&profile, &key, allowed);
                    done.call((objc2::runtime::Bool::new(allowed),));
                }),
            }
        }

        /// Private delegate: shows the hovered link's URL at the bottom left.
        #[unsafe(method(_webView:mouseDidMoveOverElement:withFlags:userInfo:))]
        fn mouse_did_move_over_element(
            &self,
            web_view: &WKWebView,
            element: Option<&AnyObject>,
            _flags: NSEventModifierFlags,
            _user_info: Option<&AnyObject>,
        ) {
            // Ignore links in background tabs.
            if !self
                .active_web_view()
                .is_some_and(|active| is_same_object(&*active, web_view))
            {
                return;
            }
            let link = element
                .filter(|element| responds_to(*element, sel!(absoluteLinkURL)))
                .and_then(|element| {
                    // SAFETY: Private getter (_WKHitTestResult absoluteLinkURL) checked with
                    // respondsToSelector:; returns NSURL or nil, type-checked via downcast.
                    let value: Option<Retained<AnyObject>> =
                        unsafe { msg_send![element, absoluteLinkURL] };
                    value?.downcast::<NSURL>().ok()
                })
                .and_then(|url| url.absoluteString());
            let url = link.map(|url| noctis_core::link_display::link_display(&url.to_string()));
            self.show_link_status(url.as_deref());
        }

        /// Private delegate: the events observed with `swipe::observe_rendering_progress`.
        #[unsafe(method(_webView:renderingProgressDidChange:))]
        fn rendering_progress_did_change(&self, web_view: &WKWebView, events: usize) {
            tabs::restore_background(web_view);
            if let Some(event) = crate::swipe::Event::rendering_progress(events) {
                crate::swipe::notify(web_view, &event);
            }
        }

        /// Private delegate: a rule list acted on a load of the page (`ad_blocks`).
        #[unsafe(method(_webView:contentRuleListWithIdentifier:performedAction:forURL:))]
        fn content_rule_list_performed_action(
            &self,
            web_view: &WKWebView,
            identifier: &NSString,
            action: &AnyObject,
            url: &NSURL,
        ) {
            if let Some(tab) = self.tab_of(web_view) {
                self.rule_list_acted(tab, web_view, identifier, action, url);
            }
        }

        /// Private delegate, as are the other navigation gesture methods.
        #[unsafe(method(_webViewDidBeginNavigationGesture:))]
        fn did_begin_navigation_gesture(&self, web_view: &WKWebView) {
            crate::swipe::notify(web_view, &crate::swipe::Event::GestureBegan);
        }

        #[unsafe(method(_webViewWillEndNavigationGesture:withNavigationToBackForwardListItem:))]
        fn will_end_navigation_gesture(
            &self,
            web_view: &WKWebView,
            item: Option<&WKBackForwardListItem>,
        ) {
            crate::swipe::notify(web_view, &crate::swipe::Event::gesture_end(item, false));
        }

        #[unsafe(method(_webViewDidEndNavigationGesture:withNavigationToBackForwardListItem:))]
        fn did_end_navigation_gesture(
            &self,
            web_view: &WKWebView,
            item: Option<&WKBackForwardListItem>,
        ) {
            crate::swipe::notify(web_view, &crate::swipe::Event::gesture_end(item, true));
        }

        #[unsafe(method(_webViewDidRemoveNavigationGestureSnapshot:))]
        fn did_remove_navigation_gesture_snapshot(&self, web_view: &WKWebView) {
            crate::swipe::notify(web_view, &crate::swipe::Event::SnapshotRemoved);
        }

        /// Private delegate: "Download Image" / "Download Linked File" from the context menu.
        #[unsafe(method(_webView:contextMenuDidCreateDownload:))]
        fn context_menu_did_create_download(&self, web_view: &WKWebView, download: &WKDownload) {
            downloads::manager(self.mtm()).start(download, self.is_private(), self.download_scope(web_view));
        }

        /// Private delegate: adjusts new tab/window items before the context menu is shown.
        #[unsafe(method(_webView:getContextMenuFromProposedMenu:forElement:userInfo:completionHandler:))]
        fn get_context_menu(
            &self,
            web_view: &WKWebView,
            menu: &NSMenu,
            element: &AnyObject,
            _user_info: Option<&AnyObject>,
            completion_handler: &block2::DynBlock<dyn Fn(*mut NSMenu)>,
        ) {
            self.adjust_context_menu(web_view, menu, element);
            if let Some(tab) = self.tab_of(web_view) {
                self.add_extension_menu_items(menu, tab);
            }
            completion_handler.call((std::ptr::from_ref::<NSMenu>(menu).cast_mut(),));
        }

        #[unsafe(method(showSecurityInfo:))]
        fn show_security_info(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                self.present_security_info(&web_view);
            }
        }

        #[unsafe(method(sitePermissionChosen:))]
        fn site_permission_chosen(&self, sender: &objc2_app_kit::NSPopUpButton) {
            if let Some(item) = sender.selectedItem() {
                site_info::choose(&item);
            }
        }

        /// representedObject is the URL.
        #[unsafe(method(openURLInNewTab:))]
        fn open_url_in_new_tab(&self, sender: &NSMenuItem) {
            let Some(url) = sender.representedObject().and_then(|o| o.downcast::<NSURL>().ok()) else {
                return;
            };
            let scope = self.current_scope();
            let configuration = self.configuration_for(&scope);
            let web_view =
                self.insert_tab_after_active(scope, &configuration, Activation::Background);
            crate::page_url::load_for_user(&web_view, &url);
        }

        /// Opens a private window when invoked from a private window.
        #[unsafe(method(openURLInNewWindow:))]
        fn open_url_in_new_window(&self, sender: &NSMenuItem) {
            let url = sender
                .representedObject()
                .and_then(|o| o.downcast::<NSURL>().ok())
                .and_then(|url| url.absoluteString())
                .and_then(|url| Url::parse(&url.to_string()).ok());
            if let Some(url) = url {
                open_browser_window(self.mtm(), None, Some(url), self.ivars().kind);
            }
        }

        #[unsafe(method(openURLInPrivateWindow:))]
        fn open_url_in_private_window(&self, sender: &NSMenuItem) {
            let url = sender
                .representedObject()
                .and_then(|o| o.downcast::<NSURL>().ok())
                .and_then(|url| url.absoluteString())
                .and_then(|url| Url::parse(&url.to_string()).ok());
            if let Some(url) = url {
                open_browser_window(self.mtm(), None, Some(url), WindowKind::Private);
            }
        }

        #[unsafe(method(addressEntered:))]
        fn address_entered(&self, sender: &NSTextField) {
            self.hide_suggestions();
            let input = sender.stringValue().to_string();
            if let Some(location) = settings_window::parse_settings_url(&input) {
                self.open_settings_location(&location);
                return;
            }
            self.close_settings();
            let Some(url) = noctis_core::resolve_location(&input, search_engine()) else {
                return;
            };
            if self.active_web_view().is_none() {
                self.open_blank_tab();
            }
            if let Some(web_view) = self.active_web_view() {
                sender.setStringValue(&NSString::from_str(url.as_str()));
                crate::webkit::load_for_user(&web_view, &url);
                self.focus_page_after_key(&web_view);
            }
        }

        #[unsafe(method(newWindow:))]
        fn new_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, WindowKind::Normal);
        }

        #[unsafe(method(newPrivateWindow:))]
        fn new_private_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, WindowKind::Private);
        }

        #[unsafe(method(newTab:))]
        fn new_tab(&self, _sender: Option<&AnyObject>) {
            // Bring this window to the front even if another window (e.g. History) is in front.
            if let Some(window) = self.ivars().window.get() {
                window.makeKeyAndOrderFront(None);
            }
            self.open_blank_tab();
            self.select_address_bar();
        }

        /// Exports the active page as a paginated PDF (in place of printing).
        #[unsafe(method(exportPDF:))]
        fn export_pdf(&self, _sender: Option<&AnyObject>) {
            let (Some(window), Some(web_view)) =
                (self.ivars().window.get().cloned(), self.active_web_view())
            else {
                return;
            };
            let mtm = self.mtm();
            let panel = NSSavePanel::savePanel(mtm);
            #[expect(deprecated, reason = "the replacement setAllowedContentTypes requires UTType")]
            panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(
                "pdf",
            )])));
            panel.setCanCreateDirectories(true);
            let title = web_view.page_title()
                .map(|t| t.to_string())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| tr!("window-pdf-default-name"));
            panel.setNameFieldStringValue(&NSString::from_str(&format!(
                "{}.pdf",
                noctis_core::page::file_stem(&title, &tr!("pages-untitled"))
            )));
            let panel_for_handler = panel.clone();
            let window_for_handler = window.clone();
            let handler = RcBlock::new(move |response: NSModalResponse| {
                if response != NSModalResponseOK {
                    return;
                }
                if let Some(url) = panel_for_handler.URL() {
                    write_pdf(&web_view, &window_for_handler, &url);
                }
            });
            panel.beginSheetModalForWindow_completionHandler(&window, &handler);
        }

        #[unsafe(method(showHistory:))]
        fn show_history(&self, _sender: Option<&AnyObject>) {
            library::show_history(self.mtm(), &self.library_space());
        }

        #[unsafe(method(showSitePermissions:))]
        fn show_site_permissions(&self, _sender: Option<&AnyObject>) {
            self.open_settings(Some(settings_window::Pane::SitePermissions));
        }

        #[unsafe(method(showBookmarks:))]
        fn show_bookmarks(&self, _sender: Option<&AnyObject>) {
            library::show_bookmarks(self.mtm(), &self.library_space());
        }

        #[unsafe(method(toggleBookmark:))]
        fn toggle_bookmark(&self, _sender: Option<&AnyObject>) {
            if let Some((url, title)) = self.current_page()
                && let Some(profile) = self.library_profile()
            {
                library::toggle_bookmark(&profile, &url, &title);
            }
        }

        /// representedObject is the URL; opens in the active tab.
        #[unsafe(method(openBookmark:))]
        fn open_bookmark(&self, sender: Option<&NSMenuItem>) {
            let Some(url) = sender
                .and_then(objc2_app_kit::NSMenuItem::representedObject)
                .and_then(|o| o.downcast::<NSString>().ok())
                .and_then(|u| Url::parse(&u.to_string()).ok())
            else {
                return;
            };
            match self.active_web_view() {
                Some(web_view) => {
                    crate::webkit::load_for_user(&web_view, &url);
                    if let Some(window) = self.ivars().window.get() {
                        window.makeFirstResponder(Some(&web_view));
                    }
                }
                None => self.open_in_new_tab(url.as_str()),
            }
        }

        #[unsafe(method(closeTab:))]
        fn close_tab(&self, _sender: Option<&AnyObject>) {
            let key = NSApplication::sharedApplication(self.mtm()).keyWindow();
            let key_is_other = key.is_some_and(|key| {
                self.window().is_none_or(|w| !std::ptr::eq(&raw const *w, &raw const *key))
            });
            // A panel of this window (the command palette) is key: nothing to close behind it.
            if !key_is_other {
                self.close_front_item();
            }
        }

        /// Reopens at its former index, with back/forward history restored.
        #[unsafe(method(reopenClosedTab:))]
        fn reopen_closed_tab(&self, _sender: Option<&AnyObject>) {
            let last = self.ivars().closed_tabs.borrow().len().checked_sub(1);
            if let Some(last) = last {
                self.reopen_closed_tab_at(last);
            }
        }

        #[unsafe(method(reopenClosedTabFromMenu:))]
        fn reopen_closed_tab_from_menu(&self, sender: Option<&AnyObject>) {
            if let Some(position) = recently_closed::position(sender) {
                self.reopen_closed_tab_at(position);
            }
        }

        #[unsafe(method(reopenClosedWindowFromMenu:))]
        fn reopen_closed_window_from_menu(&self, sender: Option<&AnyObject>) {
            if let Some(position) = recently_closed::position(sender) {
                self.reopen_closed_window_at(position);
            }
        }

        #[unsafe(method(toggleTabMute:))]
        fn toggle_tab_mute(&self, sender: &NSButton) {
            let Some(id) = TabId::from_tag(sender.tag()) else {
                return;
            };
            let web_view = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.web_view.clone());
            if let Some(web_view) = web_view {
                set_muted(&web_view, !is_muted(&web_view));
                self.refresh_tab_list();
            }
        }

        #[unsafe(method(togglePictureInPicture:))]
        fn toggle_picture_in_picture(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                picture_in_picture::toggle(&web_view);
            }
        }

        #[unsafe(method(autoPictureInPictureChanged:))]
        fn auto_picture_in_picture_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            picture_in_picture::set_auto_enabled(
                sender.state() == objc2_app_kit::NSControlStateValueOn,
            );
        }

        #[unsafe(method(toggleActiveTabMute:))]
        fn toggle_active_tab_mute(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                set_muted(&web_view, !is_muted(&web_view));
                self.refresh_tab_list();
            }
        }

        #[unsafe(method(openPasswordsApp:))]
        fn open_passwords_app_action(&self, _sender: Option<&AnyObject>) {
            passwords::open_passwords_app();
        }

        #[unsafe(method(addExtensionFromPage:))]
        fn add_extension_from_page(&self, _sender: Option<&AnyObject>) {
            self.install_extension_from_page();
        }

        #[unsafe(method(showExtensionsMenu:))]
        fn show_extensions_menu_action(&self, sender: &NSView) {
            self.show_extensions_menu(sender);
        }

        /// Extension button or extension menu item; the tag is the list index.
        #[unsafe(method(performExtensionAction:))]
        fn perform_extension_action_action(&self, sender: Option<&AnyObject>) {
            if let Some(tag) = extension_toolbar::sender_tag(sender) {
                self.perform_extension_action(tag);
            }
        }

        #[unsafe(method(toggleExtensionPinned:))]
        fn toggle_extension_pinned_action(&self, sender: Option<&AnyObject>) {
            if let Some(tag) = extension_toolbar::sender_tag(sender) {
                self.toggle_extension_pinned(tag);
            }
        }

        #[unsafe(method(showExtensionSettings:))]
        fn show_extension_settings_action(&self, _sender: Option<&AnyObject>) {
            self.show_extension_settings();
        }

        #[unsafe(method(addExtensionFromStore:))]
        fn add_extension_from_store_action(&self, _sender: Option<&AnyObject>) {
            self.add_extension_from_store();
        }

        #[unsafe(method(addExtensionFromFile:))]
        fn add_extension_from_file_action(&self, _sender: Option<&AnyObject>) {
            self.add_extension_from_file();
        }

        /// The tag is the list index.
        #[unsafe(method(addSafariExtension:))]
        fn add_safari_extension_action(&self, sender: &NSMenuItem) {
            self.add_safari_extension(sender.tag());
        }

        /// The switch's identifier names the extension.
        #[unsafe(method(extensionSwitchChanged:))]
        fn extension_switch_changed_action(&self, sender: &objc2_app_kit::NSSwitch) {
            Self::extension_switch_changed(sender);
        }

        /// The button's identifier names the extension and action.
        #[unsafe(method(extensionSpacesChanged:))]
        fn extension_spaces_changed_action(&self, sender: &objc2_app_kit::NSPopUpButton) {
            self.extension_spaces_changed(sender);
        }

        #[unsafe(method(extensionSiteAccessChanged:))]
        fn extension_site_access_changed_action(&self, sender: &objc2_app_kit::NSPopUpButton) {
            Self::extension_site_access_changed(sender);
        }

        #[unsafe(method(allowExtensionOnSite:))]
        fn allow_extension_on_site_action(&self, sender: &NSMenuItem) {
            self.allow_extension_on_site(sender);
        }

        #[unsafe(method(extensionButtonPressed:))]
        fn extension_button_pressed_action(&self, sender: &NSButton) {
            self.extension_button_pressed(sender);
        }

        /// The tag is the tab ID.
        #[unsafe(method(closeTabRow:))]
        fn close_tab_row(&self, sender: &NSButton) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.close_tab_by_id(id);
                self.refresh_hovered_tab_row();
            }
        }

        #[unsafe(method(explainSelectionInline:))]
        fn explain_selection_inline_action(&self, _sender: Option<&AnyObject>) {
            self.explain_selection_inline();
        }

        #[unsafe(method(continueInlineExplanation:))]
        fn continue_inline_explanation_action(&self, _sender: Option<&AnyObject>) {
            self.continue_inline_explanation();
        }

        #[unsafe(method(openPeekInTab:))]
        fn open_peek_in_tab_action(&self, _sender: Option<&AnyObject>) {
            self.open_peek_in_tab();
        }

        #[unsafe(method(closePeek:))]
        fn close_peek_action(&self, _sender: Option<&AnyObject>) {
            self.close_peek();
        }

        #[unsafe(method(peekContextLink:))]
        fn peek_context_link(&self, _sender: Option<&AnyObject>) {
            self.forward_context_link(context_menu::LinkTarget::Preview);
        }

        #[unsafe(method(openContextLinkInNewTab:))]
        fn open_context_link_in_new_tab(&self, _sender: Option<&AnyObject>) {
            self.forward_context_link(context_menu::LinkTarget::Tab);
        }

        #[unsafe(method(reloadTabMenuItem:))]
        fn reload_tab_menu_item(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.reload_tab(id);
            }
        }

        #[unsafe(method(duplicateTabMenuItem:))]
        fn duplicate_tab_menu_item(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.duplicate_tab(id);
            }
        }

        #[unsafe(method(copyTabURLMenuItem:))]
        fn copy_tab_url_menu_item(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.copy_tab_url(id);
            }
        }

        #[unsafe(method(bookmarkTabMenuItem:))]
        fn bookmark_tab_menu_item(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.bookmark_tab(id);
            }
        }

        #[unsafe(method(muteTabMenuItem:))]
        fn mute_tab_menu_item(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.mute_tab(id);
            }
        }

        #[unsafe(method(closeTabMenuItem:))]
        fn close_tab_menu_item(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.close_tab_by_id(id);
            }
        }

        #[unsafe(method(splitWithTab:))]
        fn split_with_tab(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.split_with(id);
            }
        }

        #[unsafe(method(unsplitTabs:))]
        fn unsplit_tabs(&self, _sender: Option<&AnyObject>) {
            self.unsplit();
        }

        #[unsafe(method(toggleSplitView:))]
        fn toggle_split_view_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_split_view();
        }

        #[unsafe(method(showCommandPalette:))]
        fn show_command_palette(&self, _sender: Option<&AnyObject>) {
            self.show_palette();
        }

        #[unsafe(method(toggleResponsiveDesignMode:))]
        fn toggle_responsive_design_mode_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_responsive_design_mode();
        }

        #[unsafe(method(responsiveDeviceSelected:))]
        fn responsive_device_selected_action(&self, sender: &objc2_app_kit::NSPopUpButton) {
            self.responsive_device_selected(sender);
        }

        #[unsafe(method(responsiveSizeEntered:))]
        fn responsive_size_entered_action(&self, _sender: Option<&AnyObject>) {
            self.responsive_size_entered();
        }

        #[unsafe(method(responsiveRotate:))]
        fn responsive_rotate_action(&self, _sender: Option<&AnyObject>) {
            self.responsive_rotate();
        }

        #[unsafe(method(responsiveScaleSelected:))]
        fn responsive_scale_selected_action(&self, sender: &objc2_app_kit::NSPopUpButton) {
            self.responsive_scale_selected(sender);
        }

        #[unsafe(method(responsiveToggleMobile:))]
        fn responsive_toggle_mobile_action(&self, _sender: Option<&AnyObject>) {
            self.responsive_toggle_mobile();
        }

        #[unsafe(method(translationEngineChanged:))]
        fn translation_engine_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            if let Some(engine) = usize::try_from(sender.indexOfSelectedItem())
                .ok()
                .and_then(|index| settings::TranslationEngine::ALL.get(index))
            {
                settings::save_translation_engine(*engine);
            }
            // Shows or hides the model row.
            self.refresh_settings_pane(settings_window::Pane::Browsing);
        }

        #[unsafe(method(translationModelChanged:))]
        fn translation_model_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            if let Some(kind) = settings::translation_engine().agent()
                && let Some(choice) = usize::try_from(sender.indexOfSelectedItem())
                    .ok()
                    .and_then(|index| kind.models().get(index))
            {
                settings::save_translation_model(kind, choice.id);
            }
        }

        #[unsafe(method(searchEngineChanged:))]
        fn search_engine_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            if let Some(engine) = usize::try_from(sender.indexOfSelectedItem())
                .ok()
                .and_then(|index| noctis_core::SearchEngine::ALL.get(index))
            {
                settings::save_search_engine(*engine);
                // Update the new tab page's input placeholder.
                shortcuts_changed();
            }
        }

        #[unsafe(method(themeChanged:))]
        fn theme_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            let Some(theme) = Theme::from_tag(sender.selectedTag()) else {
                return;
            };
            choose_theme(self.mtm(), theme);
        }

        #[unsafe(method(languageChanged:))]
        fn language_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            let language = usize::try_from(sender.selectedTag())
                .ok()
                .and_then(|index| crate::i18n::LANGUAGES.get(index))
                .map(|(code, _)| *code);
            crate::i18n::choose_language(language);
            self.refresh_settings_pane(settings_window::Pane::General);
        }

        #[unsafe(method(restartApp:))]
        fn restart_app(&self, _sender: Option<&AnyObject>) {
            crate::app::restart(self.mtm());
        }

        #[unsafe(method(settingsPaneSelected:))]
        fn settings_pane_selected(&self, sender: &NSButton) {
            self.select_settings_pane(sender.tag());
        }

        #[unsafe(method(showSettings:))]
        fn show_settings(&self, _sender: Option<&AnyObject>) {
            self.open_settings(None);
        }

        #[unsafe(method(addAgentPrompt:))]
        fn add_agent_prompt_action(&self, _sender: Option<&AnyObject>) {
            self.add_agent_prompt();
        }

        #[unsafe(method(editAgentPrompt:))]
        fn edit_agent_prompt_action(&self, sender: &NSButton) {
            self.edit_agent_prompt(sender.tag());
        }

        #[unsafe(method(deleteAgentPrompt:))]
        fn delete_agent_prompt_action(&self, sender: &NSButton) {
            self.confirm_delete_agent_prompt(sender.tag());
        }

        #[unsafe(method(agentPromptMoveUp:))]
        fn agent_prompt_move_up(&self, sender: &NSButton) {
            agent_prompt_settings::move_prompt(sender.tag(), true);
        }

        #[unsafe(method(agentPromptMoveDown:))]
        fn agent_prompt_move_down(&self, sender: &NSButton) {
            agent_prompt_settings::move_prompt(sender.tag(), false);
        }

        #[unsafe(method(registerAgentClient:))]
        fn register_agent_client_action(&self, sender: &NSButton) {
            self.confirm_register_agent_client(sender.tag());
        }

        #[unsafe(method(unregisterAgentClient:))]
        fn unregister_agent_client_action(&self, sender: &NSMenuItem) {
            self.change_agent_client(sender.tag(), false);
        }

        #[unsafe(method(showAgentClientContent:))]
        fn show_agent_client_content_action(&self, sender: &NSMenuItem) {
            self.show_agent_client_content(sender.tag());
        }

        #[unsafe(method(revealAgentClientConfig:))]
        fn reveal_agent_client_config_action(&self, sender: &NSMenuItem) {
            Self::reveal_agent_client_config(sender.tag());
        }

        #[unsafe(method(revokeAgentClient:))]
        fn revoke_agent_client_action(&self, sender: &NSButton) {
            self.revoke_agent_client(sender.tag());
        }

        #[unsafe(method(sidebarWidgetRowClicked:))]
        fn sidebar_widget_row_clicked_action(&self, sender: &NSButton) {
            self.sidebar_widget_row_clicked(sender.tag());
        }

        #[unsafe(method(sidebarMediaPlayPause:))]
        fn sidebar_media_play_pause_action(&self, sender: &NSButton) {
            self.sidebar_media_play_pause(sender.tag());
        }

        #[unsafe(method(sidebarMediaMute:))]
        fn sidebar_media_mute_action(&self, sender: &NSButton) {
            self.sidebar_media_mute(sender.tag());
        }

        #[unsafe(method(sidebarWidgetMenuToggled:))]
        fn sidebar_widget_menu_toggled(&self, sender: &NSMenuItem) {
            if let Some(kind) = sidebar_widgets::WidgetKind::from_tag(sender.tag()) {
                sidebar_widgets::toggle_widget(kind);
            }
        }

        #[unsafe(method(showWidgetSettings:))]
        fn show_widget_settings(&self, _sender: Option<&AnyObject>) {
            self.open_settings_at(settings_window::Pane::Appearance, Some("widgets"));
        }

        #[unsafe(method(sidebarWidgetSwitched:))]
        fn sidebar_widget_switched(&self, sender: &objc2_app_kit::NSSwitch) {
            if let Some(kind) = sidebar_widgets::WidgetKind::from_tag(sender.tag()) {
                sidebar_widgets::set_widget_enabled(
                    kind,
                    sender.state() == objc2_app_kit::NSControlStateValueOn,
                );
            }
        }

        #[unsafe(method(sidebarWidgetMoveUp:))]
        fn sidebar_widget_move_up(&self, sender: &NSButton) {
            if let Some(kind) = sidebar_widgets::WidgetKind::from_tag(sender.tag()) {
                sidebar_widgets::move_widget(kind, true);
            }
        }

        #[unsafe(method(sidebarWidgetMoveDown:))]
        fn sidebar_widget_move_down(&self, sender: &NSButton) {
            if let Some(kind) = sidebar_widgets::WidgetKind::from_tag(sender.tag()) {
                sidebar_widgets::move_widget(kind, false);
            }
        }

        #[unsafe(method(clockFormatChanged:))]
        fn clock_format_changed(&self, sender: &NSTextField) {
            sidebar_widgets::set_clock_format(sender.tag(), &sender.stringValue().to_string());
        }

        #[unsafe(method(clockSizeChanged:))]
        fn clock_size_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            sidebar_widgets::set_clock_size(sender.tag(), sender.selectedTag());
        }

        #[unsafe(method(clockWeightChanged:))]
        fn clock_weight_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            sidebar_widgets::set_clock_weight(sender.tag(), sender.selectedTag());
        }

        #[unsafe(method(clockDesignChanged:))]
        fn clock_design_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            sidebar_widgets::set_clock_design(sender.selectedTag());
        }

        #[unsafe(method(clockAlignmentChanged:))]
        fn clock_alignment_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            sidebar_widgets::set_clock_alignment(sender.selectedTag());
        }

        #[unsafe(method(closeSettings:))]
        fn close_settings_action(&self, _sender: Option<&AnyObject>) {
            self.close_settings();
        }

        #[unsafe(method(settingsSearchChanged:))]
        fn settings_search_changed_action(&self, sender: &objc2_app_kit::NSSearchField) {
            self.settings_search_changed(sender);
        }

        #[unsafe(method(settingsSearchResultChosen:))]
        fn settings_search_result_chosen_action(&self, sender: &NSButton) {
            self.settings_search_result_chosen(sender.tag());
        }

        #[unsafe(method(toggleFilterListDetails:))]
        fn toggle_filter_list_details_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_filter_list_details();
        }

        #[unsafe(method(clearBrowsingData:))]
        fn clear_browsing_data(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.ivars().window.get() {
                self.confirm_clear_browsing_data(window, site_data::Selection::DEFAULT);
            }
        }

        /// Shows the "..." menu below its button.
        #[unsafe(method(showMoreMenu:))]
        fn show_more_menu(&self, sender: Option<&AnyObject>) {
            let Some(button) = sender.and_then(|s| s.downcast_ref::<NSView>()) else {
                return;
            };
            if let Some(menu) = button.menu() {
                // The button is flipped, so offsetting by its height lands just below it.
                let below = NSPoint::new(0.0, button.bounds().size.height + MORE_MENU_GAP);
                menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(button));
            }
        }

        #[unsafe(method(toggleTabSidebar:))]
        fn toggle_tab_sidebar(&self, _sender: Option<&AnyObject>) {
            let hidden = !self.ivars().sidebar_hidden.get();
            self.ivars().sidebar_hidden.set(hidden);
            crate::defaults::store()
                .setBool_forKey(hidden, &NSString::from_str(DEFAULTS_SIDEBAR_HIDDEN));
            save_all_sessions();
            self.animate_sidebar();
        }

        /// Toggles the favicon-only sidebar (showing the sidebar if hidden); same state as
        /// narrowing it by dragging its edge.
        #[unsafe(method(toggleCompactSidebar:))]
        fn toggle_compact_sidebar(&self, _sender: Option<&AnyObject>) {
            let ivars = self.ivars();
            ivars.sidebar_compact.set(!ivars.sidebar_compact.get());
            if ivars.sidebar_hidden.get() {
                ivars.sidebar_hidden.set(false);
                crate::defaults::store()
                    .setBool_forKey(false, &NSString::from_str(DEFAULTS_SIDEBAR_HIDDEN));
                save_all_sessions();
            }
            self.save_sidebar_width();
            self.animate_sidebar();
        }

        #[unsafe(method(toggleChat:))]
        fn toggle_chat_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_chat();
        }

        #[unsafe(method(summarizePage:))]
        fn summarize_page(&self, _sender: Option<&AnyObject>) {
            self.ask_ai_about_page(Some(&tr!("agent-summarize-prompt")));
        }

        /// Attaches the tab and focuses the input field.
        #[unsafe(method(askAboutPage:))]
        fn ask_about_page(&self, _sender: Option<&AnyObject>) {
            self.ask_ai_about_page(None);
        }

        #[unsafe(method(explainSelection:))]
        fn explain_selection_action(&self, _sender: Option<&AnyObject>) {
            self.explain_selection();
        }

        /// Cmd-1 to Cmd-9 (tag 1-9; 9 is the last tab).
        #[unsafe(method(selectTabByNumber:))]
        fn select_tab_by_number(&self, sender: &NSMenuItem) {
            if let Ok(number) = usize::try_from(sender.tag()) {
                self.activate_tab_number(number);
            }
        }

        #[unsafe(method(selectNextTab:))]
        fn select_next_tab(&self, _sender: Option<&AnyObject>) {
            self.activate_neighbor_tab(Neighbor::Next);
        }

        #[unsafe(method(selectPreviousTab:))]
        fn select_previous_tab(&self, _sender: Option<&AnyObject>) {
            self.activate_neighbor_tab(Neighbor::Previous);
        }

        #[unsafe(method(focusAddressBar:))]
        fn focus_address_bar(&self, _sender: Option<&AnyObject>) {
            self.select_address_bar();
        }

        #[unsafe(method(splitPaneNavigation:))]
        fn split_pane_navigation_action(&self, sender: &NSButton) {
            self.split_pane_navigation(sender.tag());
        }

        #[unsafe(method(goBack:))]
        fn go_back(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.go_back();
            }
        }

        #[unsafe(method(goForward:))]
        fn go_forward(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.go_forward();
            }
        }

        #[unsafe(method(reloadPage:))]
        fn reload_page(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.reload_page();
            }
        }

        #[unsafe(method(reloadFromOrigin:))]
        fn reload_from_origin_action(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.reload_from_origin();
            }
        }

        /// Stops instead while loading.
        #[unsafe(method(reloadOrStop:))]
        fn reload_or_stop(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                if web_view.is_loading() {
                    web_view.stop_loading();
                } else {
                    web_view.reload_page();
                }
            }
        }

        /// The tag is the space index.
        #[unsafe(method(newFolderInSpace:))]
        fn new_folder_in_space(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.new_folder(space.id, None);
            }
        }

        #[unsafe(method(newFolderInCurrentSpace:))]
        fn new_folder_in_current_space(&self, _sender: Option<&AnyObject>) {
            if let Some(space) = self.current_space() {
                self.new_folder(space, None);
            }
        }

        #[unsafe(method(newSpace:))]
        fn new_space(&self, _sender: Option<&AnyObject>) {
            self.present_new_space(None);
        }

        /// The New Space sheet with the profile of the space whose index is the tag.
        #[unsafe(method(newSpaceInProfile:))]
        fn new_space_in_profile(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.present_new_space(Some(space.profile));
            }
        }

        /// The tag is the space index.
        #[unsafe(method(switchToSpace:))]
        fn switch_to_space(&self, sender: Option<&AnyObject>) {
            let target = sender_tag(sender)
                .and_then(|tag| usize::try_from(tag).ok())
                .and_then(|index| space::all().into_iter().nth(index));
            if let Some(target) = target {
                self.switch_space_with_slide(&target.id);
            }
        }

        #[unsafe(method(selectPreviousSpace:))]
        fn select_previous_space(&self, _sender: Option<&AnyObject>) {
            self.step_space(space::Direction::Previous);
        }

        #[unsafe(method(selectNextSpace:))]
        fn select_next_space(&self, _sender: Option<&AnyObject>) {
            self.step_space(space::Direction::Next);
        }

        /// An icon in the sidebar's row of spaces; the tag is the space index.
        #[unsafe(method(spaceStripPressed:))]
        fn space_strip_pressed_action(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.space_strip_pressed(index);
            }
        }

        /// Lists one space or all the current profile's spaces in the sidebar.
        #[unsafe(method(toggleSidebarMode:))]
        fn toggle_sidebar_mode_action(&self, _sender: Option<&AnyObject>) {
            if let Some(current) = self.current_space() {
                self.toggle_sidebar_mode(&current);
            }
        }

        /// The same for the profile of the space whose index is the tag.
        #[unsafe(method(toggleProfileSidebarMode:))]
        fn toggle_profile_sidebar_mode_action(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.toggle_sidebar_mode(&space.id);
            }
        }

        /// Moves the space whose index is the tag (the current space from the menu bar) one
        /// place toward the start of its profile's spaces.
        #[unsafe(method(moveSpaceUp:))]
        fn move_space_up(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)).filter(|_| !self.is_private()) {
                space_order::move_space_by(&space.id, space::Direction::Previous);
            }
        }

        /// The same toward the end.
        #[unsafe(method(moveSpaceDown:))]
        fn move_space_down(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)).filter(|_| !self.is_private()) {
                space_order::move_space_by(&space.id, space::Direction::Next);
            }
        }

        /// The tag is the space index.
        #[unsafe(method(newTabInSpace:))]
        fn new_tab_in_space_action(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.new_tab_in_space(&space);
            }
        }

        /// From the menu bar, edits the active tab's space.
        #[unsafe(method(editSpace:))]
        fn edit_space(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.present_edit_space(&space);
            }
        }

        /// From the menu bar, deletes the active tab's space.
        #[unsafe(method(deleteSpace:))]
        fn delete_space(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.confirm_delete_space(space);
            }
        }

        /// From the menu bar, edits the profile of the active tab's space.
        #[unsafe(method(editProfile:))]
        fn edit_profile(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.present_edit_profile(&space.profile);
            }
        }

        /// From the menu bar, deletes the profile of the active tab's space.
        #[unsafe(method(deleteProfile:))]
        fn delete_profile(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.confirm_delete_profile(&space.profile);
            }
        }

        /// The New Space sheet's profile choice changed.
        #[unsafe(method(spaceEditorProfileChanged:))]
        fn space_editor_profile_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            spaces::editor_profile_changed(sender);
        }

        /// Opens the space's working folder in Finder, creating it first if needed.
        #[unsafe(method(showWorkingFolder:))]
        fn show_working_folder(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.show_working_folder_of(&space.id);
            }
        }

        #[unsafe(method(showBlockedPopups:))]
        fn show_blocked_popups_action(&self, sender: &NSView) {
            self.show_blocked_popups(sender);
        }

        #[unsafe(method(openBlockedPopup:))]
        fn open_blocked_popup_action(&self, sender: &NSMenuItem) {
            self.open_blocked_popup(sender);
        }

        #[unsafe(method(allowPopupsOnSite:))]
        fn allow_popups_on_site_action(&self, sender: Option<&AnyObject>) {
            self.allow_popups_on_site(sender);
        }

        #[unsafe(method(toggleSiteContentBlocking:))]
        fn toggle_site_content_blocking(&self, _sender: Option<&AnyObject>) {
            if let Some(host) = self.active_host() {
                if let Some(scope) = space::data_scope(&self.current_scope()) {
                    crate::content_blocker::toggle_exception(&scope, &host);
                }
                self.refresh_blocker_button();
                if let Some(web_view) = self.active_web_view() {
                    web_view.reload_page();
                }
            }
        }

        #[unsafe(method(searchSuggestionsChanged:))]
        fn search_suggestions_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            settings::set_search_suggestions_enabled(
                sender.state() == objc2_app_kit::NSControlStateValueOn,
            );
        }

        #[unsafe(method(chooseDownloadFolder:))]
        fn choose_download_folder_action(&self, _sender: Option<&AnyObject>) {
            self.choose_download_folder();
        }

        #[unsafe(method(downloadAskChanged:))]
        fn download_ask_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            settings::set_ask_where_to_save(
                sender.state() == objc2_app_kit::NSControlStateValueOn,
            );
        }

        #[unsafe(method(screenshotArea:))]
        fn screenshot_area_action(&self, _sender: Option<&AnyObject>) {
            self.screenshot_area();
        }

        #[unsafe(method(screenshotVisible:))]
        fn screenshot_visible_action(&self, _sender: Option<&AnyObject>) {
            self.screenshot_visible();
        }

        #[unsafe(method(screenshotPage:))]
        fn screenshot_page_action(&self, _sender: Option<&AnyObject>) {
            self.screenshot_page();
        }

        #[unsafe(method(blockSiteAgain:))]
        fn block_site_again_action(&self, sender: &NSButton) {
            Self::block_site_again(sender);
        }

        #[unsafe(method(permissionDefaultChanged:))]
        fn permission_default_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            let permission = usize::try_from(sender.tag())
                .ok()
                .and_then(|i| site_permissions::WITH_DEFAULT.get(i).copied());
            if let (Some(permission), Some(item)) = (permission, sender.selectedItem()) {
                site_permissions::set_deny_by_default(permission, item.tag() == 1);
            }
        }

        #[unsafe(method(httpsOnlyChanged:))]
        fn https_only_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            crate::https_only::set_enabled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        #[unsafe(method(updateFilterLists:))]
        fn update_filter_lists(&self, _sender: Option<&AnyObject>) {
            crate::content_filters::update_now();
        }

        #[unsafe(method(copyPageUrl:))]
        fn copy_page_url_action(&self, _sender: Option<&AnyObject>) {
            self.copy_page_url();
        }

        #[unsafe(method(copyMarkdownLink:))]
        fn copy_markdown_link_action(&self, _sender: Option<&AnyObject>) {
            self.copy_markdown_link();
        }

        #[unsafe(method(allowAgentApproval:))]
        fn allow_agent_approval(&self, _sender: Option<&AnyObject>) {
            self.answer_approval_bar(true);
        }

        #[unsafe(method(denyAgentApproval:))]
        fn deny_agent_approval(&self, _sender: Option<&AnyObject>) {
            self.answer_approval_bar(false);
        }

        #[unsafe(method(agentConfirmChanged:))]
        fn agent_confirm_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            settings::set_agent_confirms_risky_only(sender.indexOfSelectedItem() == 1);
        }

        #[unsafe(method(terminalThemeChanged:))]
        fn terminal_theme_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            terminal_settings_rows::theme_changed(sender);
        }

        #[unsafe(method(terminalThemeNameChanged:))]
        fn terminal_theme_name_changed(&self, sender: &NSTextField) {
            terminal_settings_rows::theme_name_changed(sender);
        }

        #[unsafe(method(terminalFontChanged:))]
        fn terminal_font_changed(&self, sender: &NSTextField) {
            terminal_settings_rows::font_changed(sender);
        }

        #[unsafe(method(terminalFontSizeChanged:))]
        fn terminal_font_size_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            terminal_settings_rows::font_size_changed(sender);
        }

        #[unsafe(method(terminalScrollbackChanged:))]
        fn terminal_scrollback_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            terminal_settings_rows::scrollback_changed(sender);
        }

        #[unsafe(method(terminalOptionAsMetaChanged:))]
        fn terminal_option_as_meta_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            terminal_settings_rows::option_as_meta_changed(sender);
        }

        #[unsafe(method(terminalNotifyChanged:))]
        fn terminal_notify_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            terminal_settings_rows::notify_changed(sender);
        }

        #[unsafe(method(terminalRestoreContentChanged:))]
        fn terminal_restore_content_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            terminal_settings_rows::restore_content_changed(sender);
        }

        #[unsafe(method(terminalPreventSleepChanged:))]
        fn terminal_prevent_sleep_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            terminal_settings_rows::prevent_sleep_changed(sender);
        }

        #[unsafe(method(closeWindowShortcutChanged:))]
        fn close_window_shortcut_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            settings::set_close_window_shortcut_enabled(
                sender.state() == objc2_app_kit::NSControlStateValueOn,
            );
        }

        #[unsafe(method(agentConnectionsChanged:))]
        fn agent_connections_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            settings::set_agent_connections_allowed(
                sender.state() == objc2_app_kit::NSControlStateValueOn,
            );
        }

        #[unsafe(method(agentConnectSpaceChanged:))]
        fn agent_connect_space_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            self.show_connect_line(sender);
        }

        #[unsafe(method(copyAgentConnectSpace:))]
        fn copy_agent_connect_space(&self, _sender: Option<&AnyObject>) {
            self.copy_connect_line();
        }

        #[unsafe(method(agentDefaultSpaceChanged:))]
        fn agent_default_space_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            let index = usize::try_from(sender.indexOfSelectedItem()).ok();
            if let Some(space) = index.and_then(|i| crate::space::all().into_iter().nth(i)) {
                crate::agent::clients::set_default_space(&space.id);
            }
        }

        #[unsafe(method(rejectCookieConsentChanged:))]
        fn reject_cookie_consent_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            cookie_consent::set_enabled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        #[unsafe(method(tabStacksChanged:))]
        fn tab_stacks_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            site_stacks::set_enabled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        #[unsafe(method(defaultZoomChanged:))]
        fn default_zoom_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            site_zoom::choose_default(sender.indexOfSelectedItem());
        }

        #[unsafe(method(resetSiteZoom:))]
        fn reset_site_zoom(&self, sender: &NSButton) {
            site_zoom::reset_site(sender.tag());
        }

        #[unsafe(method(clearNeverStack:))]
        fn clear_never_stack(&self, _sender: Option<&AnyObject>) {
            site_stacks::clear_never_stacked();
        }

        #[unsafe(method(closeTabStack:))]
        fn close_tab_stack_action(&self, sender: &NSMenuItem) {
            self.close_tab_stack(sender);
        }

        #[unsafe(method(moveTabStackToFolder:))]
        fn move_tab_stack_to_folder_action(&self, sender: &NSMenuItem) {
            self.move_tab_stack_to_folder(sender);
        }

        #[unsafe(method(neverStackSite:))]
        fn never_stack_site_action(&self, sender: &NSMenuItem) {
            site_stacks::never_stack_site(sender);
        }

        #[unsafe(method(tabSleepChanged:))]
        fn tab_sleep_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            if let Some(&minutes) = usize::try_from(sender.indexOfSelectedItem())
                .ok()
                .and_then(|index| tab_sleep::CHOICES.get(index))
            {
                tab_sleep::set_minutes(minutes);
            }
        }

        #[unsafe(method(useTerminalChanged:))]
        fn use_terminal_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            let on = sender.state() == objc2_app_kit::NSControlStateValueOn;
            if on || terminal_close::terminal_may_turn_off(self.mtm()) {
                settings::set_terminal_enabled(on);
            } else {
                sender.setState(objc2_app_kit::NSControlStateValueOn);
            }
        }

        #[unsafe(method(showTour:))]
        fn show_tour(&self, _sender: Option<&AnyObject>) {
            crate::tour::show(self.mtm(), crate::tour::Launch::Later);
        }

        #[unsafe(method(makeDefaultBrowser:))]
        fn make_default_browser(&self, _sender: Option<&AnyObject>) {
            settings::make_default_browser();
        }

        #[unsafe(method(newTabAgentChanged:))]
        fn new_tab_agent_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            settings::set_new_tab_opens_agent(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        #[unsafe(method(togglePinTab:))]
        fn toggle_pin_tab(&self, sender: &NSMenuItem) {
            self.handle_folder_menu(sender, tab_groups::FolderMenu::Pin);
        }

        /// The pin on a pinned tab's row; clicking unpins.
        #[unsafe(method(unpinTabRow:))]
        fn unpin_tab_row(&self, sender: &NSButton) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.toggle_pin(id);
            }
        }

        #[unsafe(method(moveTabToFolder:))]
        fn move_tab_to_folder(&self, sender: &NSMenuItem) {
            self.handle_folder_menu(sender, tab_groups::FolderMenu::MoveTo);
        }

        #[unsafe(method(newTabFolder:))]
        fn new_tab_folder(&self, sender: &NSMenuItem) {
            self.handle_folder_menu(sender, tab_groups::FolderMenu::New);
        }

        #[unsafe(method(removeTabFromFolder:))]
        fn remove_tab_from_folder(&self, sender: &NSMenuItem) {
            self.handle_folder_menu(sender, tab_groups::FolderMenu::RemoveFrom);
        }

        #[unsafe(method(renameTabFolder:))]
        fn rename_tab_folder_action(&self, sender: &NSMenuItem) {
            self.rename_tab_folder(sender);
        }

        #[unsafe(method(deleteTabFolder:))]
        fn delete_tab_folder_action(&self, sender: &NSMenuItem) {
            tab_groups::delete_tab_folder(sender);
        }

        #[unsafe(method(sleepTab:))]
        fn sleep_tab_action(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.sleep_tab(id);
            }
        }

        #[unsafe(method(contentBlockingChanged:))]
        fn content_blocking_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            crate::content_blocker::set_enabled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        #[unsafe(method(translatePageBilingual:))]
        fn translate_page_bilingual(&self, _sender: Option<&AnyObject>) {
            self.toggle_bilingual_translation();
        }

        /// From the menu bar and the sidebar header context menu.
        #[unsafe(method(runRecipe:))]
        fn run_recipe_action(&self, sender: Option<&NSMenuItem>) {
            if let Some(id) = sender.and_then(recipes::recipe_id_of) {
                self.run_recipe(&id);
            }
        }

        #[unsafe(method(importFromBrowser:))]
        fn import_from_browser_action(&self, _sender: Option<&AnyObject>) {
            self.import_from_browser();
        }

        #[unsafe(method(showRecipeSettings:))]
        fn show_recipe_settings(&self, _sender: Option<&AnyObject>) {
            self.open_settings_at(settings_window::Pane::Agent, Some("recipes"));
        }

        #[unsafe(method(addRecipe:))]
        fn add_recipe_action(&self, _sender: Option<&AnyObject>) {
            self.add_recipe();
        }

        #[unsafe(method(runRecipeAt:))]
        fn run_recipe_at(&self, sender: &NSButton) {
            if let Some(id) = Self::recipe_id_at(sender.tag()) {
                self.run_recipe(&id);
            }
        }

        #[unsafe(method(editRecipe:))]
        fn edit_recipe_action(&self, sender: &NSButton) {
            self.edit_recipe(sender.tag());
        }

        #[unsafe(method(recipeScheduleChanged:))]
        fn recipe_schedule_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            recipe_settings::schedule_changed(sender);
        }

        #[unsafe(method(deleteRecipe:))]
        fn delete_recipe_action(&self, sender: &NSButton) {
            self.confirm_delete_recipe(sender.tag());
        }

        #[unsafe(method(toggleReader:))]
        fn toggle_reader_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_reader();
        }

        #[unsafe(method(saveMarkdownClip:))]
        fn save_markdown_clip_action(&self, _sender: Option<&AnyObject>) {
            self.save_markdown_clip();
        }

        /// Reverts to the original if already translated.
        #[unsafe(method(translatePage:))]
        fn translate_page_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_translation();
        }

        /// "Translate page" becomes "Show original" when translated; "Compact sidebar" gets a
        /// checkmark reflecting its state.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            // Written as one expression: no early bool return inside define_class!.
            let action = item.action();
            // Private windows have no spaces.
            let is_space = [sel!(newSpace:), sel!(newSpaceInProfile:), sel!(editSpace:), sel!(deleteSpace:), sel!(showWorkingFolder:), sel!(editProfile:), sel!(toggleChat:), sel!(toggleTerminal:), sel!(newTerminal:), sel!(reopenClosedTerminal:)]
                .iter()
                .any(|a| action == Some(*a));
            // AI items need a normal window with an active tab.
            let is_ai_page = [sel!(summarizePage:), sel!(askAboutPage:), sel!(explainSelection:), sel!(explainSelectionInline:)]
                .iter()
                .any(|a| action == Some(*a));
            if is_ai_page {
                self.refresh_page_agent_item(item);
            }
            // The last profile cannot be deleted.
            let is_delete_profile = action == Some(sel!(deleteProfile:));
            let is_translate = action == Some(sel!(translatePage:));
            let is_reader = action == Some(sel!(toggleReader:));
            if is_reader {
                item.setState(if self.reader_active() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            let is_clip = action == Some(sel!(saveMarkdownClip:));
            // Available without a page, but not in private windows.
            let is_space_only = action == Some(sel!(runRecipe:)) || action == Some(sel!(importFromBrowser:));
            // Bilingual translation only when not translated; reverting is done via "Show original".
            let is_bilingual = action == Some(sel!(translatePageBilingual:));
            let is_site_blocking = action == Some(sel!(toggleSiteContentBlocking:));
            let is_next_attention = action == Some(sel!(nextAttentionTerminal:));
            let is_copy_link = action == Some(sel!(copyPageUrl:)) || action == Some(sel!(copyMarkdownLink:));
            let is_screenshot = action == Some(sel!(screenshotArea:))
                || action == Some(sel!(screenshotVisible:))
                || action == Some(sel!(screenshotPage:));
            if is_site_blocking {
                let off = self.active_host().is_some_and(|h| {
                    space::data_scope(&self.current_scope())
                        .is_some_and(|scope| crate::content_blocker::is_exception(&scope, &h))
                });
                item.setState(if off {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if action == Some(sel!(toggleResponsiveDesignMode:)) {
                item.setState(if self.responsive_active() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            let is_split = action == Some(sel!(toggleSplitView:));
            let is_unsplit = action == Some(sel!(unsplitTabs:));
            let is_mute = action == Some(sel!(toggleActiveTabMute:));
            let is_pip = action == Some(sel!(togglePictureInPicture:));
            if is_pip {
                let active = self.active_web_view().is_some_and(|w| picture_in_picture::is_active(&w));
                item.setState(if active {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if is_mute {
                let muted = self.active_web_view().is_some_and(|w| is_muted(&w));
                let title = if muted { tr!("sidebar-media-unmute") } else { tr!("sidebar-media-mute") };
                item.setTitle(&NSString::from_str(&title));
            }
            if is_split {
                item.setState(if self.split_partner().is_some() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if action == Some(sel!(toggleChat:)) {
                item.setState(if self.chat_visible() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if action == Some(sel!(toggleCompactSidebar:)) {
                item.setState(if self.ivars().sidebar_compact.get() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if is_translate {
                let title = match self.active_translation() {
                    translation::Translation::Original => tr!("menu-translate-page"),
                    _ => tr!("menu-show-original"),
                };
                item.setTitle(&NSString::from_str(&title));
            }
            if let Some(enabled) = self.validate_space_item(item) {
                enabled
            } else if is_delete_profile {
                !self.is_private() && space::has_several_profiles()
            } else if is_space_only {
                !self.is_private()
            } else if is_ai_page || is_clip {
                !self.is_private() && self.active_host().is_some()
            } else if is_reader {
                self.active_host().is_some()
            } else if is_copy_link {
                self.has_page_url()
            } else if is_screenshot {
                self.active_web_view().is_some()
            } else if is_next_attention {
                !self.is_private() && terminal_attention::any()
            } else if is_site_blocking {
                crate::content_blocker::enabled() && self.active_host().is_some()
            } else if is_bilingual {
                self.active_web_view().is_some()
                    && self.active_translation() == translation::Translation::Original
            } else if is_split {
                self.active_web_view().is_some()
            } else if is_unsplit {
                self.split_partner().is_some()
            } else if is_mute {
                self.active_web_view().is_some()
            } else if is_pip {
                self.active_web_view().is_some_and(|w| picture_in_picture::has_video(&w))
            } else if is_space {
                !self.is_private()
            } else {
                !is_translate || self.active_web_view().is_some()
            }
        }

        #[unsafe(method(zoomIn:))]
        fn zoom_in(&self, _sender: Option<&AnyObject>) {
            self.step_zoom(zoom::Step::In);
        }

        #[unsafe(method(zoomOut:))]
        fn zoom_out(&self, _sender: Option<&AnyObject>) {
            self.step_zoom(zoom::Step::Out);
        }

        #[unsafe(method(actualSize:))]
        fn actual_size(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.set_page_zoom(1.0);
                self.remember_site_zoom(&web_view);
            }
            self.refresh_zoom_label();
        }

        #[unsafe(method(toggleWindowFullScreen:))]
        fn toggle_window_full_screen(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.ivars().window.get() {
                window.toggleFullScreen(None);
            }
        }

        #[unsafe(method(showWebInspector:))]
        fn show_web_inspector(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                show_inspector(&web_view);
            }
        }

        #[unsafe(method(showFindBar:))]
        fn show_find_bar(&self, _sender: Option<&AnyObject>) {
            let (Some(find_bar), Some(window)) =
                (self.ivars().find_bar.get(), self.ivars().window.get())
            else {
                return;
            };
            find_bar.glass.refresh_theme();
            self.set_find_bar_open(true);
            window.makeFirstResponder(Some(&find_bar.field));
            select_all_text(&find_bar.field);
        }

        #[unsafe(method(findCaseSensitiveChanged:))]
        fn find_case_sensitive_changed(&self, _sender: Option<&AnyObject>) {
            let on = !self.ivars().find_case_sensitive.get();
            self.ivars().find_case_sensitive.set(on);
            self.draw_find_bar();
            self.find(Direction::Forward, FindMode::NewQuery);
        }

        /// Puts the selected text (in a text field, else on the page) in the find bar and
        /// searches for it.
        #[unsafe(method(useSelectionForFind:))]
        fn use_selection_for_find(&self, _sender: Option<&AnyObject>) {
            let field_selection = self
                .ivars()
                .window
                .get()
                .and_then(|w| w.firstResponder())
                .and_then(|r| r.downcast::<NSTextView>().ok())
                .map(|view| {
                    let range = view.selectedRange();
                    view.string()
                        .substringWithRange(range)
                        .to_string()
                        .trim()
                        .to_owned()
                })
                .filter(|text| !text.is_empty());
            if let Some(text) = field_selection {
                self.find_text(&text);
                return;
            }
            let Some(web_view) = self.active_web_view() else {
                return;
            };
            let this = self.retain();
            let done = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit calls this on the main thread with an NSString or nil.
                let text = unsafe { result.as_ref() }
                    .and_then(|r| r.downcast_ref::<NSString>())
                    .map(|s| s.to_string().trim().to_owned())
                    .filter(|s| !s.is_empty());
                if let Some(text) = text {
                    this.find_text(&text);
                }
            });
            web_view.evaluate_script("window.getSelection().toString()", Some(&done));
        }

        #[unsafe(method(findNext:))]
        fn find_next(&self, _sender: Option<&AnyObject>) {
            self.find(Direction::Forward, FindMode::Next);
        }

        #[unsafe(method(findPrevious:))]
        fn find_previous(&self, _sender: Option<&AnyObject>) {
            self.find(Direction::Backward, FindMode::Next);
        }

        /// Called on every keystroke.
        #[unsafe(method(findFieldChanged:))]
        fn find_field_changed(&self, _sender: Option<&AnyObject>) {
            self.find(Direction::Forward, FindMode::NewQuery);
        }

        #[unsafe(method(closeFindBar:))]
        fn close_find_bar_action(&self, _sender: Option<&AnyObject>) {
            self.close_find_bar();
        }

        #[unsafe(method(showDownloadsPanel:))]
        fn show_downloads_panel(&self, _sender: Option<&AnyObject>) {
            self.toggle_downloads_panel();
        }

        #[unsafe(method(showAllDownloads:))]
        fn show_all_downloads(&self, _sender: Option<&AnyObject>) {
            self.close_downloads_panel();
            self.show_downloads_page();
        }

        #[unsafe(method(downloadsPanelRow:))]
        fn downloads_panel_row(&self, sender: &AnyObject) {
            self.downloads_panel_row_pressed(sender);
        }

        #[unsafe(method(showDownloads:))]
        fn show_downloads(&self, _sender: Option<&AnyObject>) {
            self.show_downloads_page();
        }

        #[unsafe(method(reopenClosedTerminal:))]
        fn reopen_closed_terminal_action(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.reopen_closed_terminal(index);
            }
        }

        #[unsafe(method(nextAttentionTerminal:))]
        fn next_attention_terminal(&self, _sender: Option<&AnyObject>) {
            self.show_next_attention_terminal();
        }

        #[unsafe(method(newTerminal:))]
        fn new_terminal_action(&self, _sender: Option<&AnyObject>) {
            self.new_terminal();
        }

        #[unsafe(method(closeTerminalButton:))]
        fn close_terminal_button(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.close_terminal_confirming(index);
            }
        }

        #[unsafe(method(closeTerminal:))]
        fn close_terminal_action(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.close_terminal_confirming(index);
            }
        }

        #[unsafe(method(toggleTerminal:))]
        fn toggle_terminal(&self, _sender: Option<&AnyObject>) {
            if self.ivars().terminal_visible.get() {
                self.hide_terminal();
            } else if settings::terminal_enabled() {
                self.show_terminal();
            }
        }
    }
);

impl WindowController {
    /// Enabled state and icon (SF Symbol name and description; `None` to keep) for a toolbar
    /// button: back/forward availability and the reload/stop toggle.
    fn toolbar_button_state(&self, identifier: &str) -> (bool, Option<(&'static str, String)>) {
        let web_view = self.active_web_view();
        match identifier {
            ITEM_BACK => (web_view.is_some_and(|w| w.can_go_back()), None),
            ITEM_FORWARD => (web_view.is_some_and(|w| w.can_go_forward()), None),
            ITEM_RELOAD => {
                let loading = web_view.as_ref().is_some_and(|w| w.is_loading());
                let icon = if loading {
                    ("xmark", tr!("window-stop-loading"))
                } else {
                    ("arrow.clockwise", tr!("window-reload"))
                };
                (web_view.is_some(), Some(icon))
            }
            _ => (true, None),
        }
    }

    /// Matches toolbar and sidebar backgrounds to whether the window is active.
    pub(crate) fn refresh_chrome_backdrop(&self) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let active = window.isKeyWindow() || window.isMainWindow();
        for backdrop in [
            ivars.toolbar_backdrop.get(),
            ivars.sidebar.get(),
            ivars.frame_backdrop.get(),
        ]
        .into_iter()
        .flatten()
        {
            ui::set_chrome_backdrop_active(backdrop, active);
        }
        self.refresh_chrome_backdrop_for_settings();
        if let Some(panel) = self.chat_panel() {
            panel.set_active(active);
        }
        self.set_new_tab_page_active(active);
        if let Some(panel) = ivars.terminal_panel.get() {
            crate::terminal::set_panel_active(panel, active);
        }
        // Changing the theme deactivates the window, so refresh floating Glass backgrounds here too.
        if let Some(find_bar) = ivars.find_bar.get() {
            find_bar.glass.refresh_theme();
        }
        if let Some(link_status) = ivars.link_status.get() {
            link_status.glass.refresh_theme();
        }
        self.refresh_approval_bar_theme();
    }

    pub(crate) fn is_private(&self) -> bool {
        self.ivars().kind == WindowKind::Private
    }

    fn is_recording_history(&self) -> bool {
        !self.is_private()
    }

    /// `None` before open_window.
    pub(crate) fn window(&self) -> Option<&NSWindow> {
        self.ivars().window.get().map(|w| &**w)
    }

    pub(crate) fn bring_tab_to_front(&self, id: TabId) {
        if let Some(window) = self.window() {
            window.makeKeyAndOrderFront(None);
        }
        self.activate_tab(id);
    }

    pub(crate) fn find_tab(&self, matches: impl Fn(&WKWebView) -> bool) -> Option<TabId> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find_map(|tab| matches(&tab.web_view).then_some(tab.id))
    }

    pub(crate) fn find_web_view(
        &self,
        matches: impl Fn(&WKWebView) -> bool,
    ) -> Option<Retained<WKWebView>> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|tab| matches(&tab.web_view))
            .map(|tab| tab.web_view.clone())
    }

    /// Shows an NSAlert as a sheet on this window and calls `on_response` with the pressed button;
    /// without a window, calls it immediately with `NSModalResponseAbort`. The sheet is kept in
    /// `sheets` until closed.
    pub(crate) fn present_alert_sheet(
        &self,
        alert: &NSAlert,
        on_response: impl Fn(NSModalResponse) + 'static,
    ) {
        let Some(window) = self.window() else {
            on_response(NSModalResponseAbort);
            return;
        };
        let sheet: Retained<NSWindow> = alert.window();
        self.ivars().sheets.borrow_mut().push(sheet.clone());
        let this = self.retain();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            this.ivars()
                .sheets
                .borrow_mut()
                .retain(|s| !std::ptr::eq(&raw const **s, &raw const *sheet));
            on_response(response);
        });
        alert.beginSheetModalForWindow_completionHandler(window, Some(&handler));
    }

    pub(crate) fn new(mtm: MainThreadMarker, kind: WindowKind) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            kind,
            tabs: RefCell::new(tab_list::TabList::new(kind)),
            split_ratio: Cell::new(split::DEFAULT_SPLIT_RATIO),
            ..Ivars::default()
        });
        // SAFETY: Calls NSObject's init exactly once, right after setting the ivars.
        unsafe { msg_send![super(this), init] }
    }

    pub(crate) fn open_window(&self, saved: Option<session::SavedWindow>, url: Option<Url>) {
        let mtm = self.mtm();
        let ivars = self.ivars();
        self.load_preferences();
        // Restore sidebar visibility, chat column width and terminal height from the saved window.
        if let Some(hidden) = saved.as_ref().and_then(|s| s.sidebar_hidden) {
            ivars.sidebar_hidden.set(hidden);
        }
        if let Some(width) = saved.as_ref().and_then(|s| s.chat_width) {
            ivars
                .chat_width
                .set(width.clamp(crate::chat::CHAT_MIN_WIDTH, crate::chat::CHAT_MAX_WIDTH));
        }
        if let Some(height) = saved.as_ref().and_then(|s| s.terminal_height) {
            ivars.terminal_height.set(height);
        }
        let window = self.make_browser_window();
        // Private windows use dark appearance and a purple-tinted address bar to stand out.
        if self.is_private() {
            window.setAppearance(
                // SAFETY: Reads a constant defined by AppKit.
                NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
            );
        }
        self.make_address_bar();
        self.make_toolbar(&window);
        let saved_frame = saved.as_ref().and_then(|s| s.frame.clone());

        let root = window.contentView().expect("window has a content view");
        let bounds = root.bounds();

        // Blur around the page panel (backmost; positioned in layout_content).
        let frame_backdrop = ui::chrome_backdrop(mtm);
        root.addSubview(&frame_backdrop);
        let _ = ivars.frame_backdrop.set(frame_backdrop);

        // Web view area: a rounded panel slightly inset from the window (positioned in layout_content).
        let container = NSView::initWithFrame(NSView::alloc(mtm), bounds);
        ui::round_corners(&container, radius::PANEL);
        root.addSubview(&container);

        // Toolbar background blur, above the page (height set in layout_content).
        let backdrop = ui::chrome_backdrop(mtm);
        backdrop.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        root.addSubview(&backdrop);
        let _ = ivars.toolbar_backdrop.set(backdrop);

        let (sidebar, tab_list) = self.make_sidebar();
        root.addSubview(&sidebar);
        let _ = ivars.sidebar.set(sidebar);
        let _ = ivars.tab_list.set(tab_list);
        // Sidebar edge, placed above the page so it receives drags.
        let divider = sidebar::make_sidebar_divider(mtm);
        root.addSubview(&divider);
        let _ = ivars.sidebar_divider.set(divider);

        let find_bar = find_bar::make(mtm, self, ProtocolObject::from_ref(self));
        root.addSubview(&find_bar.view);
        let _ = ivars.find_bar.set(find_bar);

        let link_status = link_status::LinkStatus::new(mtm);
        root.addSubview(&link_status.view);
        let _ = ivars.link_status.set(link_status);

        let _ = ivars.window.set(window.clone());
        // Track toolbar height changes (e.g. full screen) to relayout the sidebar and page.
        // SAFETY: Removed in window_closed with the same self and key; context is unused (null).
        unsafe {
            window.addObserver_forKeyPath_options_context(
                self,
                &NSString::from_str("contentLayoutRect"),
                NSKeyValueObservingOptions::New,
                std::ptr::null_mut(),
            );
        }
        let _ = ivars.container.set(container);
        // Private windows get a configuration that shares no cookies etc. with other windows;
        // normal windows use per-profile configurations.
        if self.is_private() {
            let _ = ivars.configuration.set(private_configuration(mtm));
        }

        // Place the window only after building its content; otherwise it grows by the toolbar height.
        self.place_window(&window, saved_frame.as_deref());
        window.makeKeyAndOrderFront(None);

        // The terminal and chat from the previous session reopen when their space and tab are shown
        // (sync_tab_panels).
        self.restore_tabs(saved, url);
        // On a new tab page, focus the address bar as when opening a new tab.
        if self.new_tab_page_shown() {
            self.select_address_bar();
        } else if let Some(web_view) = self.active_web_view() {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// Reads sidebar visibility and terminal height preferences.
    fn load_preferences(&self) {
        let ivars = self.ivars();
        let defaults = crate::defaults::store();
        let width = defaults.doubleForKey(&NSString::from_str(DEFAULTS_SIDEBAR_WIDTH));
        let compact = if width > 0.0 {
            width <= SIDEBAR_COMPACT_WIDTH
        } else {
            defaults.boolForKey(&NSString::from_str(DEFAULTS_SIDEBAR_COMPACT_LEGACY))
        };
        ivars.sidebar_compact.set(compact);
        ivars.sidebar_width.set(if width > SIDEBAR_COMPACT_WIDTH {
            width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH)
        } else {
            SIDEBAR_WIDTH
        });
        ivars
            .sidebar_hidden
            .set(defaults.boolForKey(&NSString::from_str(DEFAULTS_SIDEBAR_HIDDEN)));
        self.load_chat_width();
        let terminal_height = defaults.doubleForKey(&NSString::from_str(DEFAULTS_TERMINAL_HEIGHT));
        ivars.terminal_height.set(if terminal_height > 0.0 {
            terminal_height
        } else {
            TERMINAL_DEFAULT_HEIGHT
        });
    }

    /// Windows after the first are offset from the front window.
    fn make_browser_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            // Extend the page under a translucent toolbar.
            | NSWindowStyleMask::FullSizeContentView;
        // SAFETY: NSWindow's designated initializer initWithContentRect:styleMask:backing:defer:, with correctly typed arguments.
        let window: Retained<BrowserWindow> = unsafe {
            msg_send![
                BrowserWindow::alloc(mtm),
                initWithContentRect: NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(INITIAL_WIDTH, INITIAL_HEIGHT),
                ),
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        let window: Retained<NSWindow> = Retained::into_super(window);
        keep_when_closed(&window);
        window.setTitle(&NSString::from_str(crate::app::APP_NAME));
        // Unified title bar and toolbar without visible title text (the title is still used by the
        // Window menu and Mission Control). Compact height (~38pt) is the thinnest NSToolbar allows.
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setToolbarStyle(NSWindowToolbarStyle::UnifiedCompact);
        // Hide the standard title bar background; toolbar_backdrop provides a desktop-revealing blur.
        window.setTitlebarAppearsTransparent(true);
        window.setDelegate(Some(ProtocolObject::from_ref(self)));
        window
    }

    /// Saved windows restore their frame. Later windows match the front window's size, offset
    /// slightly; the first uses the last-used frame, or is centered on screen.
    fn place_window(&self, window: &NSWindow, saved: Option<&str>) {
        if let Some(frame) = saved {
            window.setFrameFromString(&NSString::from_str(frame));
            return;
        }
        let front = front_controller()
            .filter(|c| !is_same_object(&**c, self))
            .and_then(|c| c.ivars().window.get().cloned());
        match front {
            Some(front) => {
                let frame = front.frame();
                window.setFrame_display(NSRect::new(window.frame().origin, frame.size), false);
                let top_left = NSPoint::new(frame.origin.x, frame.origin.y + frame.size.height);
                window.cascadeTopLeftFromPoint(window.cascadeTopLeftFromPoint(top_left));
            }
            None => match crate::defaults::store()
                .stringForKey(&NSString::from_str(DEFAULTS_WINDOW_FRAME))
            {
                Some(frame) => window.setFrameFromString(&frame),
                None => window.center(),
            },
        }
    }

    /// Saves the frame for the next launch.
    fn remember_frame(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        // Don't save before the window is shown (while it is being placed) or in full screen.
        if !window.isVisible() {
            return;
        }
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return;
        }
        if !crate::profile::is_temporary() {
            // SAFETY: Stores an NSString value.
            unsafe {
                crate::defaults::store().setObject_forKey(
                    Some(&window.stringWithSavedFrame()),
                    &NSString::from_str(DEFAULTS_WINDOW_FRAME),
                );
            }
        }
        crate::app::save_all_sessions();
    }

    /// `None` when there are no tabs to save.
    pub(crate) fn saved_window(&self) -> Option<session::SavedWindow> {
        let ivars = self.ivars();
        if self.is_private() {
            return None;
        }
        let tabs = ivars.tabs.borrow();
        let mut saved = Vec::new();
        let mut selected = Vec::new();
        // Indexes of the Split View tabs among the saved tabs.
        let pair = ivars.split.get();
        let (mut split_left, mut split_right) = (None, None);
        for tab in tabs.iter().filter(|t| !t.hidden) {
            let Some(entry) = snapshot_tab(tab) else {
                continue;
            };
            if tabs.layout().selected_in(&tab.scope) == Some(tab.id) {
                selected.push(saved.len());
            }
            if let Some((left, right)) = pair {
                if tab.id == left {
                    split_left = Some(saved.len());
                } else if tab.id == right {
                    split_right = Some(saved.len());
                }
            }
            saved.push(entry);
        }
        // Drop the pair if either side isn't saved (empty page).
        let split = split_left.zip(split_right);
        let collapsed = ivars.tabs.borrow().collapsed();
        let frame = ivars
            .window
            .get()
            .map(|window| window.stringWithSavedFrame().to_string());
        (!saved.is_empty()).then_some(session::SavedWindow {
            tabs: saved,
            selected,
            current: self.current_space(),
            collapsed,
            recent: tabs.layout().recent_spaces(),
            frame,
            sidebar_hidden: Some(ivars.sidebar_hidden.get()),
            chat_width: Some(ivars.chat_width.get()),
            terminal_height: Some(ivars.terminal_height.get()),
            split,
            split_ratio: split.map(|_| self.split_ratio()),
            terminals: self.saved_terminals(),
            open_terminals: self.open_terminal_spaces(),
        })
    }

    /// Removes tab observers and drops the window from the saved session.
    pub(crate) fn window_closed(&self) {
        // Removing from CONTROLLERS drops the last strong reference, so keep self alive until return.
        let keep = self.retain();
        self.end_space_slide();
        if let Some(saved) = self.saved_window() {
            recently_closed::remember_window(saved);
        }
        self.remember_terminals_on_close();
        let ids: Vec<TabId> = self.ivars().tabs.borrow().iter().map(|t| t.id).collect();
        for id in ids {
            self.notify_extension_tab_closing(id, true);
        }
        Self::notify_extension_window(&keep, extension_bridge::WindowEvent::Closed);
        let tabs: Vec<Tab> = self.ivars().tabs.borrow_mut().drain();
        for tab in &tabs {
            self.release_tab(tab, tabs::Teardown::WindowClosed);
        }
        self.hide_suggestions();
        if let Some(window) = self.ivars().window.get() {
            // SAFETY: Removes the observer added in open_window with the same self and key.
            unsafe {
                window.removeObserver_forKeyPath(self, &NSString::from_str("contentLayoutRect"));
            }
            window.setDelegate(None);
        }
        let last_private = self.is_private() && !downloads_button::other_private_window_open(self);
        registry::unregister(self);
        if last_private {
            self.forget_private_session();
        }
        save_all_sessions();
    }

    /// Undoes the observers and delegates set up in insert_tab.
    pub(crate) fn detach_web_view(&self, web_view: &WKWebView) {
        // SAFETY: insert_tab made self observe these keys and set self as delegate.
        unsafe {
            for key in OBSERVED_KEYS {
                web_view.removeObserver_forKeyPath(self, &NSString::from_str(key));
            }
            web_view.setNavigationDelegate(None);
            web_view.setUIDelegate(None);
        }
        // Remove the whole host view (it also contains Web Inspector if open).
        if let Some(host) = tabs::tab_host(web_view) {
            host.removeFromSuperview();
        }
        web_view.removeFromSuperview();
        crate::swipe::notify(web_view, &crate::swipe::Event::Closed);
        security::forget(web_view);
        self.cancel_held_dialogs(web_view);
        crate::prompts::forget_page_dialogs(web_view);
        crate::https_only::forget(web_view);
        crate::notifications::forget_page(web_view);
        self.ivars()
            .blocked_port_pages
            .borrow_mut()
            .retain(|w| !is_same_object(&**w, web_view));
    }
}

/// Tag of the sending menu item or button (`None` otherwise). Menu bar items have tag 0, so
/// space menu bar items use -1 to tell them apart.
fn sender_tag(sender: Option<&AnyObject>) -> Option<isize> {
    let sender = sender?;
    let tag = if let Some(item) = sender.downcast_ref::<NSMenuItem>() {
        item.tag()
    } else {
        sender.downcast_ref::<NSButton>()?.tag()
    };
    (tag >= 0).then_some(tag)
}

impl WindowController {
    /// Camera, microphone and location permission: uses the space's stored decision, otherwise
    /// asks and stores it. Multiple `permissions` (camera + mic) are granted only if all are
    /// allowed. Private windows ask every time and store nothing.
    fn ask_site_permission(
        &self,
        web_view: &WKWebView,
        origin: &WKSecurityOrigin,
        what: &str,
        permissions: &[Permission],
        done: impl Fn(bool) + 'static,
    ) {
        let denied_by_default = permissions
            .iter()
            .any(|p| site_permissions::deny_by_default(*p));
        let key = site_permissions::origin_key(origin);
        // Private windows, and origins without a host, ask every time and store nothing.
        let profile = match self.data_scope_of(web_view) {
            Some(DataScope::Profile(profile)) if site_permissions::is_rememberable(&key) => {
                Some(profile)
            }
            _ => None,
        };
        let Some(profile) = profile else {
            match site_permissions::answer(None, denied_by_default) {
                Answer::Allow => done(true),
                Answer::Deny => done(false),
                Answer::Ask => self.present_permission(origin, what, false, done),
            }
            return;
        };
        site_permissions::touch(&profile, &key);
        let saved: Vec<Option<bool>> = permissions
            .iter()
            .map(|p| site_permissions::get(&profile, *p, &key))
            .collect();
        match site_permissions::answer(Some(&saved), denied_by_default) {
            Answer::Allow => {
                done(true);
                return;
            }
            Answer::Deny => {
                done(false);
                return;
            }
            Answer::Ask => {}
        }
        let permissions = permissions.to_vec();
        self.present_permission(origin, what, true, move |granted| {
            for permission in &permissions {
                site_permissions::set(&profile, *permission, &key, granted);
            }
            done(granted);
        });
    }
}

/// Saves and applies `theme`, then refreshes theme-dependent surfaces such as floating Glass backgrounds.
pub(crate) fn choose_theme(mtm: MainThreadMarker, theme: Theme) {
    theme.save();
    theme.apply(mtm);
    for controller in all_controllers() {
        controller.refresh_chrome_backdrop();
    }
}

impl WindowController {
    /// Gives the shown page the keyboard when nothing in the window has it, as the page's own
    /// `autofocus` would; it can't take the keyboard itself (`webkit::suppress_page_focus`).
    fn focus_page_if_nothing_focused(&self, web_view: &WKWebView) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let is_active = self
            .active_web_view()
            .is_some_and(|active| is_same_object(&*active, web_view));
        let nothing_focused = window
            .firstResponder()
            .is_none_or(|responder| is_same_object(&*responder, &***window));
        if is_active && nothing_focused {
            window.makeFirstResponder(Some(web_view));
        }
    }

    /// Focuses `web_view` once the key being handled (Return in the address bar) is done;
    /// otherwise the same key reaches an autofocused input on the page and submits the form.
    pub(crate) fn focus_page_after_key(&self, web_view: &WKWebView) {
        if let Some(window) = self.ivars().window.get() {
            // SAFETY: NSObject's `- performSelector:withObject:afterDelay:` (no return value,
            // delay is an f64 NSTimeInterval); the run loop retains web_view until the call.
            unsafe {
                let _: () = msg_send![
                    &**window,
                    performSelector: sel!(makeFirstResponder:),
                    withObject: web_view,
                    afterDelay: 0.0f64
                ];
            }
        }
    }

    /// A restored or woken tab keeps its saved page until a page of its own commits; blank pages
    /// and error pages don't count.
    fn forget_restoring_on_commit(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>) {
        let is_error_page = navigation.is_some_and(|navigation| {
            self.ivars()
                .error_pages
                .borrow()
                .iter()
                .any(|n| std::ptr::eq(&raw const **n, navigation))
        });
        let is_blank =
            crate::page_url::committed(web_view).is_none_or(|url| crate::page_url::is_blank(&url));
        if is_error_page || is_blank {
            return;
        }
        if let Some(tab) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| std::ptr::eq(&raw const *t.web_view, web_view))
        {
            tab.restoring = None;
        }
    }

    /// The URL `page_url` names for `web_view` may have changed; refreshes what shows it.
    fn page_url_settled(&self, web_view: &WKWebView) {
        if let Some(tab) = self.tab_of(web_view) {
            self.schedule_page_refresh(PageRefresh {
                tab_list: true,
                tab_order: true,
                active_tab: self.active_tab() == Some(tab),
            });
        }
    }

    fn schedule_page_refresh(&self, owed: PageRefresh) {
        let pending = self.ivars().page_refresh.take();
        let merged = pending.map_or(owed, |p| PageRefresh {
            tab_list: p.tab_list || owed.tab_list,
            tab_order: p.tab_order || owed.tab_order,
            active_tab: p.active_tab || owed.active_tab,
        });
        self.ivars().page_refresh.set(Some(merged));
        if pending.is_none() {
            // SAFETY: NSObject's `- performSelector:withObject:afterDelay:` with a selector this
            // class implements (no arguments, no return value); the run loop retains self until
            // the call. It runs in the default mode, after event tracking such as a swipe.
            unsafe {
                let _: () = msg_send![
                    self,
                    performSelector: sel!(applyPageRefresh),
                    withObject: Option::<&AnyObject>::None,
                    afterDelay: 0.0f64
                ];
            }
        }
    }
}
