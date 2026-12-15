// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! メニューバー。

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

pub(crate) fn build_main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    fn item(
        mtm: MainThreadMarker,
        title: &str,
        action: Option<Sel>,
        key: &str,
    ) -> Retained<NSMenuItem> {
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                action,
                &NSString::from_str(key),
            )
        }
    }

    fn with_modifiers(
        item: Retained<NSMenuItem>,
        mask: NSEventModifierFlags,
    ) -> Retained<NSMenuItem> {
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

    let command_shift = NSEventModifierFlags::Command | NSEventModifierFlags::Shift;
    let command_option = NSEventModifierFlags::Command | NSEventModifierFlags::Option;

    let main = NSMenu::new(mtm);
    main.addItem(&submenu(
        mtm,
        "noctis",
        &[
            item(mtm, "noctis を隠す", Some(sel!(hide:)), "h"),
            with_modifiers(
                item(mtm, "ほかを隠す", Some(sel!(hideOtherApplications:)), "h"),
                command_option,
            ),
            item(mtm, "すべてを表示", Some(sel!(unhideAllApplications:)), ""),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "設定…", Some(sel!(showSettings:)), ","),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "noctis を終了", Some(sel!(terminate:)), "q"),
        ],
    ));

    let mut file_items = vec![
        item(mtm, "新規タブ", Some(sel!(newTab:)), "t"),
        item(mtm, "新規ウィンドウ", Some(sel!(newWindow:)), "n"),
        with_modifiers(
            item(
                mtm,
                "新規プライベートウィンドウ",
                Some(sel!(newPrivateWindow:)),
                "n",
            ),
            command_shift,
        ),
        item(mtm, "タブを閉じる", Some(sel!(closeTab:)), "w"),
        NSMenuItem::separatorItem(mtm),
        item(mtm, "PDF として書き出す…", Some(sel!(exportPDF:)), ""),
        with_modifiers(
            item(
                mtm,
                "閉じたタブを開き直す",
                Some(sel!(reopenClosedTab:)),
                "t",
            ),
            command_shift,
        ),
        NSMenuItem::separatorItem(mtm),
        with_modifiers(
            item(mtm, "次のタブを表示", Some(sel!(selectNextTab:)), "]"),
            command_shift,
        ),
        with_modifiers(
            item(mtm, "前のタブを表示", Some(sel!(selectPreviousTab:)), "["),
            command_shift,
        ),
        NSMenuItem::separatorItem(mtm),
    ];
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
        file_items.push(entry);
    }
    main.addItem(&submenu(mtm, "ファイル", &file_items));

    // 編集操作はファーストレスポンダ（WKWebView やアドレスバー）が処理する
    main.addItem(&submenu(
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
            item(mtm, "検索…", Some(sel!(showFindBar:)), "f"),
            item(mtm, "次を検索", Some(sel!(findNext:)), "g"),
            with_modifiers(
                item(mtm, "前を検索", Some(sel!(findPrevious:)), "g"),
                command_shift,
            ),
        ],
    ));
    main.addItem(&submenu(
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
        ],
    ));
    main.addItem(&submenu(
        mtm,
        "履歴",
        &[item(
            mtm,
            "すべての履歴を表示",
            Some(sel!(showHistory:)),
            "y",
        )],
    ));
    main.addItem(&submenu(
        mtm,
        BOOKMARKS_MENU_TITLE,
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
                command_option,
            ),
            NSMenuItem::separatorItem(mtm),
        ],
    ));
    main.addItem(&submenu(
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
                command_option,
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
        ],
    ));
    main
}

/// メニューバーの「ブックマーク」メニュー。先頭の固定の項目の数（後ろにブックマークを並べる）
pub(crate) const BOOKMARKS_MENU_TITLE: &str = "ブックマーク";

pub(crate) const BOOKMARKS_MENU_FIXED_ITEMS: isize = 3;

/// 「ブックマーク」メニューに並べる最大数
pub(crate) const BOOKMARKS_MENU_LIMIT: usize = 50;
