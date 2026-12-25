// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The main menu bar.

use crate::cocoa::menu_item;
use crate::window::command::{Command, command_of};
use std::cell::OnceCell;

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

/// Number of fixed items at the top of the Bookmarks menu; bookmarks follow them.
pub(crate) const BOOKMARKS_MENU_FIXED_ITEMS: isize = 3;

/// Maximum number of bookmarks listed in the Bookmarks menu.
pub(crate) const BOOKMARKS_MENU_LIMIT: usize = 50;

const COMMAND_SHIFT: NSEventModifierFlags =
    NSEventModifierFlags(NSEventModifierFlags::Command.0 | NSEventModifierFlags::Shift.0);
const COMMAND_OPTION: NSEventModifierFlags =
    NSEventModifierFlags(NSEventModifierFlags::Command.0 | NSEventModifierFlags::Option.0);
const COMMAND_OPTION_SHIFT: NSEventModifierFlags = NSEventModifierFlags(
    NSEventModifierFlags::Command.0
        | NSEventModifierFlags::Option.0
        | NSEventModifierFlags::Shift.0,
);

thread_local! {
    /// Repopulated with bookmarks each time it opens.
    static BOOKMARKS_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
    static RECENTLY_CLOSED_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
    /// Develop > Recently Closed Terminals, rebuilt each time it opens.
    static CLOSED_TERMINALS_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
    /// Repopulated with the current space's enabled extensions each time it opens.
    static EXTENSIONS_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
    /// The Space menu, whose list of spaces is rebuilt when spaces change.
    static SPACE_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
    /// Space > Run Recipe submenu, repopulated when recipes change.
    static RECIPES_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
}

fn recipes_menu_item(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item = submenu(mtm, &tr!("menu-run-recipe"), &[]);
    if let Some(menu) = item.submenu() {
        crate::window::fill_recipe_menu(&menu, None, mtm);
        RECIPES_MENU.with(|m| {
            let _ = m.set(menu);
        });
    }
    item
}

pub(crate) fn refresh_recipes_menu(mtm: MainThreadMarker) {
    if let Some(menu) = RECIPES_MENU.with(|m| m.get().cloned()) {
        crate::window::fill_recipe_menu(&menu, None, mtm);
    }
}

pub(crate) fn build_main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let main = NSMenu::new(mtm);
    main.addItem(&app_menu(mtm));
    main.addItem(&file_menu(mtm));
    main.addItem(&edit_menu(mtm));
    main.addItem(&view_menu(mtm));
    main.addItem(&page_menu(mtm));
    main.addItem(&history_menu(mtm));
    let bookmarks = bookmarks_menu_item(mtm);
    if let Some(menu) = bookmarks.submenu() {
        BOOKMARKS_MENU.with(|m| {
            let _ = m.set(menu);
        });
    }
    main.addItem(&bookmarks);
    main.addItem(&space_menu(mtm));
    let extensions = submenu(mtm, &tr!("menu-extensions"), &[]);
    if let Some(menu) = extensions.submenu() {
        EXTENSIONS_MENU.with(|m| {
            let _ = m.set(menu);
        });
    }
    main.addItem(&extensions);
    main.addItem(&develop_menu(mtm));
    let window = window_menu(mtm);
    let help = submenu(
        mtm,
        &tr!("menu-help"),
        &[
            item(mtm, &tr!("menu-show-tour"), Some(sel!(showTour:)), ""),
            item(
                mtm,
                &tr!("menu-third-party-licenses"),
                Some(sel!(showLicenses:)),
                "",
            ),
        ],
    );
    main.addItem(&window);
    main.addItem(&help);
    // Registering these lets AppKit add the window list (Window) and the menu search field (Help).
    let app = NSApplication::sharedApplication(mtm);
    app.setWindowsMenu(window.submenu().as_deref());
    app.setHelpMenu(help.submenu().as_deref());
    hide_terminal_items(&main, !crate::window::settings::terminal_enabled());
    main
}

/// Hides or shows the main menu's terminal items to match the setting.
pub(crate) fn apply_terminal_setting(mtm: MainThreadMarker) {
    if let Some(main) = NSApplication::sharedApplication(mtm).mainMenu() {
        hide_terminal_items(&main, !crate::window::settings::terminal_enabled());
    }
}

/// ⇧⌘W for Close Window, or none when turned off in settings.
fn close_window_key() -> &'static str {
    if crate::window::settings::close_window_shortcut_enabled() {
        "w"
    } else {
        ""
    }
}

pub(crate) fn apply_close_window_setting(mtm: MainThreadMarker) {
    if let Some(item) = NSApplication::sharedApplication(mtm)
        .mainMenu()
        .and_then(|main| find_action(&main, sel!(performClose:)))
    {
        item.setKeyEquivalent(&NSString::from_str(close_window_key()));
    }
}

fn find_action(menu: &NSMenu, action: Sel) -> Option<Retained<NSMenuItem>> {
    menu.itemArray().iter().find_map(|item| {
        if item.action() == Some(action) {
            Some(item)
        } else {
            item.submenu()
                .and_then(|submenu| find_action(&submenu, action))
        }
    })
}

/// Tag of `terminal_separator`.
const TERMINAL_SEPARATOR_TAG: isize = -2;

/// Hides or shows the terminal items in `menu` and its submenus; hidden items ignore their shortcuts.
pub(crate) fn hide_terminal_items(menu: &NSMenu, hidden: bool) {
    let actions = [
        sel!(toggleTerminal:),
        sel!(newTerminal:),
        sel!(nextAttentionTerminal:),
    ];
    for item in menu.itemArray() {
        if item
            .action()
            .is_some_and(|action| actions.contains(&action))
            || (item.isSeparatorItem() && item.tag() == TERMINAL_SEPARATOR_TAG)
        {
            item.setHidden(hidden);
        }
        if let Some(submenu) = item.submenu() {
            if is_closed_terminals_menu(&submenu) {
                item.setHidden(hidden);
            } else {
                hide_terminal_items(&submenu, hidden);
            }
        }
    }
}

/// `None` before `build_main_menu`.
pub(crate) fn bookmarks_menu() -> Option<Retained<NSMenu>> {
    BOOKMARKS_MENU.with(|m| m.get().cloned())
}

/// `None` before `build_main_menu`.
pub(crate) fn extensions_menu() -> Option<Retained<NSMenu>> {
    EXTENSIONS_MENU.with(|m| m.get().cloned())
}

pub(crate) fn is_extensions_menu(menu: &NSMenu) -> bool {
    EXTENSIONS_MENU.with(|m| {
        m.get()
            .is_some_and(|b| crate::ui::is_same_object(&**b, menu))
    })
}

fn recently_closed_item(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item = submenu(mtm, &tr!("menu-recently-closed"), &[]);
    if let Some(menu) = item.submenu() {
        RECENTLY_CLOSED_MENU.with(|m| {
            let _ = m.set(menu);
        });
    }
    item
}

/// `None` before `build_main_menu`.
pub(crate) fn recently_closed_menu() -> Option<Retained<NSMenu>> {
    RECENTLY_CLOSED_MENU.with(|m| m.get().cloned())
}

fn closed_terminals_item(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item = submenu(mtm, &tr!("menu-recently-closed-terminals"), &[]);
    if let Some(menu) = item.submenu() {
        CLOSED_TERMINALS_MENU.with(|m| {
            let _ = m.set(menu);
        });
    }
    item
}

/// `None` before `build_main_menu`.
pub(crate) fn closed_terminals_menu() -> Option<Retained<NSMenu>> {
    CLOSED_TERMINALS_MENU.with(|m| m.get().cloned())
}

pub(crate) fn is_closed_terminals_menu(menu: &NSMenu) -> bool {
    CLOSED_TERMINALS_MENU.with(|m| {
        m.get()
            .is_some_and(|b| crate::ui::is_same_object(&**b, menu))
    })
}

pub(crate) fn is_recently_closed_menu(menu: &NSMenu) -> bool {
    RECENTLY_CLOSED_MENU.with(|m| {
        m.get()
            .is_some_and(|b| crate::ui::is_same_object(&**b, menu))
    })
}

pub(crate) fn is_bookmarks_menu(menu: &NSMenu) -> bool {
    BOOKMARKS_MENU.with(|m| {
        m.get()
            .is_some_and(|b| crate::ui::is_same_object(&**b, menu))
    })
}

fn item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    key: &str,
) -> Retained<NSMenuItem> {
    menu_item(mtm, title, action, key)
}

/// A menu bar item that runs `command` in the front window.
fn command(
    mtm: MainThreadMarker,
    title: &str,
    command: &Command,
    key: &str,
) -> Retained<NSMenuItem> {
    let item = menu_item(mtm, title, None, key);
    crate::window::command::set_menu_bar_command(&item, command);
    item
}

fn with_modifiers(item: Retained<NSMenuItem>, mask: NSEventModifierFlags) -> Retained<NSMenuItem> {
    item.setKeyEquivalentModifierMask(mask);
    item
}

fn submenu(
    mtm: MainThreadMarker,
    title: &str,
    items: &[Retained<NSMenuItem>],
) -> Retained<NSMenuItem> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
    for i in items {
        menu.addItem(i);
    }
    let holder = item(mtm, title, None, "");
    holder.setSubmenu(Some(&menu));
    holder
}

fn app_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        crate::app::APP_NAME,
        &[
            item(
                mtm,
                &tr!("menu-about"),
                Some(sel!(orderFrontStandardAboutPanel:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            item(mtm, &tr!("menu-settings"), Some(sel!(showSettings:)), ","),
            item(
                mtm,
                &tr!("menu-site-permissions"),
                Some(sel!(showSitePermissions:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            item(mtm, &tr!("menu-hide-app"), Some(sel!(hide:)), "h"),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-hide-others"),
                    Some(sel!(hideOtherApplications:)),
                    "h",
                ),
                COMMAND_OPTION,
            ),
            item(
                mtm,
                &tr!("menu-show-all"),
                Some(sel!(unhideAllApplications:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            item(mtm, &tr!("menu-quit"), Some(sel!(terminate:)), "q"),
        ],
    )
}

fn screenshot_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        &tr!("menu-screenshot"),
        &[
            item(
                mtm,
                &tr!("menu-screenshot-area"),
                Some(sel!(screenshotArea:)),
                "",
            ),
            item(
                mtm,
                &tr!("menu-screenshot-visible"),
                Some(sel!(screenshotVisible:)),
                "",
            ),
            item(
                mtm,
                &tr!("menu-screenshot-page"),
                Some(sel!(screenshotPage:)),
                "",
            ),
        ],
    )
}

fn file_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        &tr!("menu-file"),
        &[
            item(mtm, &tr!("menu-new-tab"), Some(sel!(newTab:)), "t"),
            item(mtm, &tr!("menu-new-window"), Some(sel!(newWindow:)), "n"),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-new-private-window"),
                    Some(sel!(newPrivateWindow:)),
                    "n",
                ),
                COMMAND_SHIFT,
            ),
            item(
                mtm,
                &tr!("menu-open-location"),
                Some(sel!(focusAddressBar:)),
                "l",
            ),
            NSMenuItem::separatorItem(mtm),
            item(mtm, &tr!("menu-close-tab"), Some(sel!(closeTab:)), "w"),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-close-window"),
                    Some(sel!(performClose:)),
                    close_window_key(),
                ),
                COMMAND_SHIFT,
            ),
            NSMenuItem::separatorItem(mtm),
            item(
                mtm,
                &tr!("menu-import-from-browser"),
                Some(sel!(importFromBrowser:)),
                "",
            ),
        ],
    )
}

/// Edit actions are handled by the first responder (WKWebView or the address bar).
fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        &tr!("menu-edit"),
        &[
            item(mtm, &tr!("menu-undo"), Some(sel!(undo:)), "z"),
            item(mtm, &tr!("menu-redo"), Some(sel!(redo:)), "Z"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, &tr!("menu-cut"), Some(sel!(cut:)), "x"),
            item(mtm, &tr!("menu-copy"), Some(sel!(copy:)), "c"),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-copy-page-url"),
                    Some(sel!(copyPageUrl:)),
                    "c",
                ),
                COMMAND_SHIFT,
            ),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-copy-markdown-link"),
                    Some(sel!(copyMarkdownLink:)),
                    "c",
                ),
                COMMAND_OPTION_SHIFT,
            ),
            item(mtm, &tr!("menu-paste"), Some(sel!(paste:)), "v"),
            item(mtm, &tr!("menu-select-all"), Some(sel!(selectAll:)), "a"),
            NSMenuItem::separatorItem(mtm),
            item(
                mtm,
                &tr!("menu-open-passwords"),
                Some(sel!(openPasswordsApp:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            submenu(
                mtm,
                &tr!("menu-find-submenu"),
                &[
                    item(mtm, &tr!("menu-find"), Some(sel!(showFindBar:)), "f"),
                    item(mtm, &tr!("menu-find-next"), Some(sel!(findNext:)), "g"),
                    with_modifiers(
                        item(
                            mtm,
                            &tr!("menu-find-previous"),
                            Some(sel!(findPrevious:)),
                            "g",
                        ),
                        COMMAND_SHIFT,
                    ),
                    item(
                        mtm,
                        &tr!("menu-use-selection-for-find"),
                        Some(sel!(useSelectionForFind:)),
                        "e",
                    ),
                ],
            ),
        ],
    )
}

/// Show or hide the sidebar, its compact form, and whether it lists all spaces.
fn sidebar_items(mtm: MainThreadMarker) -> [Retained<NSMenuItem>; 3] {
    [
        with_modifiers(
            item(
                mtm,
                &tr!("menu-toggle-sidebar"),
                Some(sel!(toggleTabSidebar:)),
                "s",
            ),
            NSEventModifierFlags::Command | NSEventModifierFlags::Control,
        ),
        item(
            mtm,
            &tr!("menu-compact-sidebar"),
            Some(sel!(toggleCompactSidebar:)),
            "",
        ),
        command(
            mtm,
            &tr!("menu-show-all-spaces"),
            &Command::ToggleAllSpaces { space: None },
            "",
        ),
    ]
}

fn view_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        &tr!("menu-view"),
        &sidebar_items(mtm)
            .into_iter()
            .chain([
                with_modifiers(
                    item(mtm, &tr!("menu-agent"), Some(sel!(toggleChat:)), "a"),
                    NSEventModifierFlags::Command | NSEventModifierFlags::Control,
                ),
                NSMenuItem::separatorItem(mtm),
                item(
                    mtm,
                    &tr!("menu-command-palette"),
                    Some(sel!(showCommandPalette:)),
                    "k",
                ),
                with_modifiers(
                    item(
                        mtm,
                        &tr!("menu-split-view"),
                        Some(sel!(toggleSplitView:)),
                        "v",
                    ),
                    NSEventModifierFlags::Command | NSEventModifierFlags::Control,
                ),
                item(
                    mtm,
                    &tr!("menu-exit-split-view"),
                    Some(sel!(unsplitTabs:)),
                    "",
                ),
                NSMenuItem::separatorItem(mtm),
                item(mtm, &tr!("menu-zoom-in"), Some(sel!(zoomIn:)), "+"),
                item(mtm, &tr!("menu-zoom-out"), Some(sel!(zoomOut:)), "-"),
                item(mtm, &tr!("menu-actual-size"), Some(sel!(actualSize:)), "0"),
                NSMenuItem::separatorItem(mtm),
                with_modifiers(
                    item(
                        mtm,
                        &tr!("menu-show-downloads"),
                        Some(sel!(showDownloads:)),
                        "l",
                    ),
                    COMMAND_OPTION,
                ),
            ])
            .collect::<Vec<_>>(),
    )
}

/// Actions on the current page.
fn page_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        &tr!("menu-page"),
        &[
            item(mtm, &tr!("menu-reload"), Some(sel!(reloadPage:)), "r"),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-reload-from-origin"),
                    Some(sel!(reloadFromOrigin:)),
                    "r",
                ),
                COMMAND_SHIFT.union(NSEventModifierFlags::Option),
            ),
            NSMenuItem::separatorItem(mtm),
            with_modifiers(
                item(mtm, &tr!("menu-reader"), Some(sel!(toggleReader:)), "r"),
                COMMAND_SHIFT,
            ),
            item(
                mtm,
                &tr!("menu-translate-page"),
                Some(sel!(translatePage:)),
                "",
            ),
            item(
                mtm,
                &tr!("menu-translate-bilingual"),
                Some(sel!(translatePageBilingual:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            item(
                mtm,
                &tr!("menu-summarize-page", known = "no", agent = ""),
                Some(sel!(summarizePage:)),
                "",
            ),
            item(
                mtm,
                &tr!("menu-ask-about-page", known = "no", agent = ""),
                Some(sel!(askAboutPage:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            item(
                mtm,
                &tr!("menu-allow-ads-on-site"),
                Some(sel!(toggleSiteContentBlocking:)),
                "",
            ),
            item(
                mtm,
                &tr!("menu-picture-in-picture"),
                Some(sel!(togglePictureInPicture:)),
                "",
            ),
            // The title switches to Unmute Tab in validateMenuItem.
            with_modifiers(
                item(
                    mtm,
                    &tr!("sidebar-media-mute"),
                    Some(sel!(toggleActiveTabMute:)),
                    "m",
                ),
                COMMAND_SHIFT,
            ),
            NSMenuItem::separatorItem(mtm),
            item(
                mtm,
                &tr!("menu-save-markdown"),
                Some(sel!(saveMarkdownClip:)),
                "",
            ),
            item(mtm, &tr!("menu-export-pdf"), Some(sel!(exportPDF:)), ""),
            screenshot_menu(mtm),
        ],
    )
}

/// Edit, move and delete act on the current tab's space and its profile. The list of spaces
/// follows Next Space (see [`refresh_space_menu`]).
fn space_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let control_command = NSEventModifierFlags::Control | NSEventModifierFlags::Command;
    let current = || None;
    let items = [
        command(
            mtm,
            &tr!("menu-new-space"),
            &Command::NewSpace { space: current() },
            "",
        ),
        NSMenuItem::separatorItem(mtm),
        with_modifiers(
            command(
                mtm,
                &tr!("menu-previous-space"),
                &Command::SelectAdjacentSpace { next: false },
                "[",
            ),
            control_command,
        ),
        with_modifiers(
            command(
                mtm,
                &tr!("menu-next-space"),
                &Command::SelectAdjacentSpace { next: true },
                "]",
            ),
            control_command,
        ),
        NSMenuItem::separatorItem(mtm),
        NSMenuItem::separatorItem(mtm),
        command(
            mtm,
            &tr!("menu-edit-space"),
            &Command::EditSpace { space: current() },
            "",
        ),
        command(
            mtm,
            &tr!("spaces-show-working-folder"),
            &Command::ShowWorkingFolder { space: current() },
            "",
        ),
        recipes_menu_item(mtm),
        NSMenuItem::separatorItem(mtm),
        command(
            mtm,
            &tr!("menu-move-space-up"),
            &Command::MoveSpace {
                space: current(),
                up: true,
            },
            "",
        ),
        command(
            mtm,
            &tr!("menu-move-space-down"),
            &Command::MoveSpace {
                space: current(),
                up: false,
            },
            "",
        ),
        NSMenuItem::separatorItem(mtm),
        command(
            mtm,
            &tr!("menu-edit-profile"),
            &Command::EditProfile { space: current() },
            "",
        ),
        NSMenuItem::separatorItem(mtm),
        command(
            mtm,
            &tr!("menu-delete-space"),
            &Command::DeleteSpace { space: current() },
            "",
        ),
        command(
            mtm,
            &tr!("menu-delete-profile"),
            &Command::DeleteProfile { space: current() },
            "",
        ),
    ];
    let space = submenu(mtm, &tr!("menu-space"), &items);
    if let Some(menu) = space.submenu() {
        fill_space_list(&menu, mtm);
        SPACE_MENU.with(|m| {
            let _ = m.set(menu);
        });
    }
    space
}

/// Puts the spaces, under their profile's name when there are several, after Next Space and its
/// separator.
fn fill_space_list(menu: &NSMenu, mtm: MainThreadMarker) {
    let listed = |item: &NSMenuItem| {
        matches!(command_of(item), Some(Command::SwitchToSpace { .. })) || item.isSectionHeader()
    };
    for item in menu.itemArray() {
        if listed(&item) {
            menu.removeItem(&item);
        }
    }
    let Some(next) = menu
        .itemArray()
        .iter()
        .position(|item| command_of(&item) == Some(Command::SelectAdjacentSpace { next: true }))
    else {
        return;
    };
    let mut at = next + 2;
    let several = crate::space::has_several_profiles();
    let mut profile = None;
    for space in crate::space::all() {
        if several && profile.as_ref() != Some(&space.profile) {
            let header = NSMenuItem::sectionHeaderWithTitle(
                &NSString::from_str(&crate::space::profile_name(&space.profile)),
                mtm,
            );
            menu.insertItem_atIndex(&header, isize::try_from(at).unwrap_or(isize::MAX));
            at += 1;
            profile = Some(space.profile.clone());
        }
        let entry = command(
            mtm,
            &space.name,
            &Command::SwitchToSpace {
                space: space.id.as_str().to_owned(),
            },
            "",
        );
        menu.insertItem_atIndex(&entry, isize::try_from(at).unwrap_or(isize::MAX));
        at += 1;
    }
}

/// Rebuilds the Space menu's list of spaces after spaces change.
pub(crate) fn refresh_space_menu(mtm: MainThreadMarker) {
    if let Some(menu) = SPACE_MENU.with(|m| m.get().cloned()) {
        fill_space_list(&menu, mtm);
    }
}

fn history_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        &tr!("menu-history"),
        &[
            item(mtm, &tr!("menu-back"), Some(sel!(goBack:)), "["),
            item(mtm, &tr!("menu-forward"), Some(sel!(goForward:)), "]"),
            NSMenuItem::separatorItem(mtm),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-reopen-closed-tab"),
                    Some(sel!(reopenClosedTab:)),
                    "t",
                ),
                COMMAND_SHIFT,
            ),
            recently_closed_item(mtm),
            NSMenuItem::separatorItem(mtm),
            item(
                mtm,
                &tr!("menu-show-all-history"),
                Some(sel!(showHistory:)),
                "y",
            ),
            NSMenuItem::separatorItem(mtm),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-clear-browsing-data"),
                    Some(sel!(clearBrowsingData:)),
                    "\u{8}",
                ),
                COMMAND_SHIFT,
            ),
        ],
    )
}

fn bookmarks_menu_item(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        &tr!("menu-bookmarks"),
        &[
            item(
                mtm,
                &tr!("menu-bookmark-page"),
                Some(sel!(toggleBookmark:)),
                "d",
            ),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-show-all-bookmarks"),
                    Some(sel!(showBookmarks:)),
                    "b",
                ),
                COMMAND_OPTION,
            ),
            NSMenuItem::separatorItem(mtm),
        ],
    )
}

/// AppKit appends the list of open windows.
fn window_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let mut items = vec![
        item(
            mtm,
            &tr!("menu-minimize"),
            Some(sel!(performMiniaturize:)),
            "m",
        ),
        item(mtm, &tr!("menu-zoom"), Some(sel!(performZoom:)), ""),
        NSMenuItem::separatorItem(mtm),
        with_modifiers(
            item(
                mtm,
                &tr!("menu-previous-tab"),
                Some(sel!(selectPreviousTab:)),
                "[",
            ),
            COMMAND_SHIFT,
        ),
        with_modifiers(
            item(mtm, &tr!("menu-next-tab"), Some(sel!(selectNextTab:)), "]"),
            COMMAND_SHIFT,
        ),
    ];
    // ⌘1–⌘9 work as shortcuts without appearing in the menu.
    for number in 1..=9 {
        let title = if number == 9 {
            tr!("menu-last-tab")
        } else {
            tr!("menu-tab-number", number = number)
        };
        let entry = item(
            mtm,
            &title,
            Some(sel!(selectTabByNumber:)),
            &number.to_string(),
        );
        entry.setTag(number);
        entry.setHidden(true);
        entry.setAllowsKeyEquivalentWhenHidden(true);
        items.push(entry);
    }
    items.extend([
        NSMenuItem::separatorItem(mtm),
        item(
            mtm,
            &tr!("menu-bring-all-to-front"),
            Some(sel!(arrangeInFront:)),
            "",
        ),
    ]);
    submenu(mtm, &tr!("menu-window"), &items)
}

fn develop_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        &tr!("menu-develop"),
        &[
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-show-web-inspector"),
                    Some(sel!(showWebInspector:)),
                    "i",
                ),
                COMMAND_OPTION,
            ),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-responsive-design-mode"),
                    Some(sel!(toggleResponsiveDesignMode:)),
                    "r",
                ),
                COMMAND_OPTION,
            ),
            terminal_separator(mtm),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-toggle-terminal"),
                    Some(sel!(toggleTerminal:)),
                    "`",
                ),
                NSEventModifierFlags::Control,
            ),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-new-terminal"),
                    Some(sel!(newTerminal:)),
                    "`",
                ),
                NSEventModifierFlags::Control.union(NSEventModifierFlags::Option),
            ),
            with_modifiers(
                item(
                    mtm,
                    &tr!("menu-next-attention-terminal"),
                    Some(sel!(nextAttentionTerminal:)),
                    "j",
                ),
                NSEventModifierFlags::Control.union(NSEventModifierFlags::Command),
            ),
            closed_terminals_item(mtm),
        ],
    )
}

/// A separator above terminal items, hidden with them.
pub(crate) fn terminal_separator(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let separator = NSMenuItem::separatorItem(mtm);
    separator.setTag(TERMINAL_SEPARATOR_TAG);
    separator
}
