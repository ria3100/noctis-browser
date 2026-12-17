// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The main menu bar.

use crate::cocoa::menu_item;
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

thread_local! {
    /// Repopulated with bookmarks each time it opens.
    static BOOKMARKS_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
    /// Repopulated with the current space's enabled extensions each time it opens.
    static EXTENSIONS_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
    /// View > Run Recipe submenu, repopulated when recipes change.
    static RECIPES_MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
}

fn recipes_menu_item(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item = submenu(mtm, "レシピを実行", &[]);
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
    main.addItem(&history_menu(mtm));
    main.addItem(&space_menu(mtm));
    let bookmarks = bookmarks_menu_item(mtm);
    if let Some(menu) = bookmarks.submenu() {
        BOOKMARKS_MENU.with(|m| {
            let _ = m.set(menu);
        });
    }
    main.addItem(&bookmarks);
    let extensions = submenu(mtm, "拡張機能", &[]);
    if let Some(menu) = extensions.submenu() {
        EXTENSIONS_MENU.with(|m| {
            let _ = m.set(menu);
        });
    }
    main.addItem(&extensions);
    main.addItem(&develop_menu(mtm));
    let window = window_menu(mtm);
    let help = submenu(mtm, "ヘルプ", &[]);
    main.addItem(&window);
    main.addItem(&help);
    // Registering these lets AppKit add the window list (Window) and the menu search field (Help).
    let app = NSApplication::sharedApplication(mtm);
    app.setWindowsMenu(window.submenu().as_deref());
    app.setHelpMenu(help.submenu().as_deref());
    main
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
        "noctis",
        &[
            item(mtm, "noctis を隠す", Some(sel!(hide:)), "h"),
            with_modifiers(
                item(mtm, "ほかを隠す", Some(sel!(hideOtherApplications:)), "h"),
                COMMAND_OPTION,
            ),
            item(mtm, "すべてを表示", Some(sel!(unhideAllApplications:)), ""),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "設定…", Some(sel!(showSettings:)), ","),
            item(mtm, "サイトの許可…", Some(sel!(showSitePermissions:)), ""),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "noctis を終了", Some(sel!(terminate:)), "q"),
        ],
    )
}

fn file_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let mut items = vec![
        item(mtm, "新規タブ", Some(sel!(newTab:)), "t"),
        item(mtm, "新規ウィンドウ", Some(sel!(newWindow:)), "n"),
        with_modifiers(
            item(
                mtm,
                "新規プライベートウィンドウ",
                Some(sel!(newPrivateWindow:)),
                "n",
            ),
            COMMAND_SHIFT,
        ),
        item(mtm, "タブを閉じる", Some(sel!(closeTab:)), "w"),
        NSMenuItem::separatorItem(mtm),
        item(mtm, "PDF として書き出す…", Some(sel!(exportPDF:)), ""),
        item(
            mtm,
            "ほかのブラウザから取り込む…",
            Some(sel!(importFromBrowser:)),
            "",
        ),
        item(
            mtm,
            "Markdown で作業フォルダに保存",
            Some(sel!(saveMarkdownClip:)),
            "",
        ),
        with_modifiers(
            item(
                mtm,
                "閉じたタブを開き直す",
                Some(sel!(reopenClosedTab:)),
                "t",
            ),
            COMMAND_SHIFT,
        ),
        NSMenuItem::separatorItem(mtm),
        with_modifiers(
            item(mtm, "次のタブを表示", Some(sel!(selectNextTab:)), "]"),
            COMMAND_SHIFT,
        ),
        with_modifiers(
            item(mtm, "前のタブを表示", Some(sel!(selectPreviousTab:)), "["),
            COMMAND_SHIFT,
        ),
    ];
    // ⌘1–⌘9 work as shortcuts without appearing in the menu.
    for number in 1..=9 {
        let title = if number == 9 {
            "最後のタブを表示".to_owned()
        } else {
            format!("{number} 番目のタブを表示")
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
    submenu(mtm, "ファイル", &items)
}

/// Edit actions are handled by the first responder (WKWebView or the address bar).
fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        "編集",
        &[
            item(mtm, "取り消す", Some(sel!(undo:)), "z"),
            item(mtm, "やり直す", Some(sel!(redo:)), "Z"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "カット", Some(sel!(cut:)), "x"),
            item(mtm, "コピー", Some(sel!(copy:)), "c"),
            item(mtm, "ペースト", Some(sel!(paste:)), "v"),
            item(mtm, "すべてを選択", Some(sel!(selectAll:)), "a"),
            NSMenuItem::separatorItem(mtm),
            item(
                mtm,
                "パスワードアプリを開く",
                Some(sel!(openPasswordsApp:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "検索…", Some(sel!(showFindBar:)), "f"),
            item(mtm, "次を検索", Some(sel!(findNext:)), "g"),
            with_modifiers(
                item(mtm, "前を検索", Some(sel!(findPrevious:)), "g"),
                COMMAND_SHIFT,
            ),
        ],
    )
}

fn view_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        "表示",
        &[
            with_modifiers(
                item(
                    mtm,
                    "サイドバーの表示を切り替える",
                    Some(sel!(toggleTabSidebar:)),
                    "s",
                ),
                NSEventModifierFlags::Command | NSEventModifierFlags::Control,
            ),
            item(
                mtm,
                "コンパクトなサイドバー",
                Some(sel!(toggleCompactSidebar:)),
                "",
            ),
            with_modifiers(
                item(mtm, "エージェント", Some(sel!(toggleChat:)), "a"),
                NSEventModifierFlags::Command | NSEventModifierFlags::Control,
            ),
            recipes_menu_item(mtm),
            item(
                mtm,
                "このページを AI で要約",
                Some(sel!(summarizePage:)),
                "",
            ),
            item(
                mtm,
                "このページについて AI に質問",
                Some(sel!(askAboutPage:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "場所を開く", Some(sel!(focusAddressBar:)), "l"),
            item(mtm, "再読み込み", Some(sel!(reloadPage:)), "r"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "戻る", Some(sel!(goBack:)), "["),
            item(mtm, "進む", Some(sel!(goForward:)), "]"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "拡大", Some(sel!(zoomIn:)), "+"),
            item(mtm, "縮小", Some(sel!(zoomOut:)), "-"),
            item(mtm, "実際のサイズ", Some(sel!(actualSize:)), "0"),
            NSMenuItem::separatorItem(mtm),
            item(
                mtm,
                "コマンドパレット",
                Some(sel!(showCommandPalette:)),
                "k",
            ),
            item(mtm, "Split View", Some(sel!(toggleSplitView:)), ""),
            NSMenuItem::separatorItem(mtm),
            with_modifiers(
                item(mtm, "リーダーモード", Some(sel!(toggleReader:)), "r"),
                COMMAND_SHIFT,
            ),
            item(mtm, "ページを翻訳", Some(sel!(translatePage:)), ""),
            item(
                mtm,
                "原文と訳文を並べて翻訳",
                Some(sel!(translatePageBilingual:)),
                "",
            ),
            item(
                mtm,
                "このサイトで広告をブロックしない",
                Some(sel!(toggleSiteContentBlocking:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            with_modifiers(
                item(mtm, "ダウンロードを表示", Some(sel!(showDownloads:)), "l"),
                COMMAND_OPTION,
            ),
        ],
    )
}

/// Edit and delete act on the current tab's space. Tag -1 distinguishes these items from the
/// sidebar context menu's.
fn space_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let items = [
        item(mtm, "新規スペース…", Some(sel!(newSpace:)), ""),
        NSMenuItem::separatorItem(mtm),
        item(mtm, "スペースを編集…", Some(sel!(editSpace:)), ""),
        item(mtm, "スペースを削除…", Some(sel!(deleteSpace:)), ""),
    ];
    for menu_item in &items {
        menu_item.setTag(-1);
    }
    submenu(mtm, "スペース", &items)
}

fn history_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        "履歴",
        &[item(
            mtm,
            "すべての履歴を表示",
            Some(sel!(showHistory:)),
            "y",
        )],
    )
}

fn bookmarks_menu_item(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        "ブックマーク",
        &[
            item(
                mtm,
                "このページをブックマークに追加",
                Some(sel!(toggleBookmark:)),
                "d",
            ),
            with_modifiers(
                item(
                    mtm,
                    "すべてのブックマークを表示",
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
    submenu(
        mtm,
        "ウィンドウ",
        &[
            item(mtm, "しまう", Some(sel!(performMiniaturize:)), "m"),
            item(mtm, "拡大／縮小", Some(sel!(performZoom:)), ""),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "すべてを手前に移動", Some(sel!(arrangeInFront:)), ""),
        ],
    )
}

fn develop_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    submenu(
        mtm,
        "開発",
        &[
            with_modifiers(
                item(
                    mtm,
                    "Web インスペクタを表示",
                    Some(sel!(showWebInspector:)),
                    "i",
                ),
                COMMAND_OPTION,
            ),
            with_modifiers(
                item(
                    mtm,
                    "レスポンシブデザインモード",
                    Some(sel!(toggleResponsiveDesignMode:)),
                    "r",
                ),
                COMMAND_OPTION,
            ),
            with_modifiers(
                item(
                    mtm,
                    "ターミナルの表示を切り替える",
                    Some(sel!(toggleTerminal:)),
                    "`",
                ),
                NSEventModifierFlags::Control,
            ),
            with_modifiers(
                item(
                    mtm,
                    "スペースのターミナルを追加",
                    Some(sel!(newSpaceTerminal:)),
                    "`",
                ),
                NSEventModifierFlags::Control.union(NSEventModifierFlags::Option),
            ),
        ],
    )
}
