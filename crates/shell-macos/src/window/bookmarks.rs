// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ブックマークの星と「ブックマーク」メニュー。

use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{NSColor, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

use crate::library;
use crate::menu::{BOOKMARKS_MENU_FIXED_ITEMS, BOOKMARKS_MENU_LIMIT};
use crate::ui::symbol_image;
use crate::window::WindowController;
use crate::window::sidebar::default_favicon;

impl WindowController {
    /// アドレスバーの星を、表示中のページがブックマークにあるかに合わせる
    pub(crate) fn refresh_bookmark_button(&self) {
        let Some(button) = self.ivars().bookmark_button.get() else {
            return;
        };
        let url = self
            .current_page()
            .map(|(url, _)| url)
            .filter(|url| library::is_bookmarkable(url));
        let Some(url) = url else {
            button.setHidden(true);
            return;
        };
        let bookmarked = library::is_bookmarked(&url);
        let (symbol, label) = if bookmarked {
            ("star.fill", "ブックマークから削除")
        } else {
            ("star", "ブックマークに追加")
        };
        button.setImage(symbol_image(symbol, label).as_deref());
        button.setToolTip(Some(&NSString::from_str(label)));
        let tint = if bookmarked {
            NSColor::systemYellowColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        button.setContentTintColor(Some(&tint));
        button.setHidden(false);
    }

    /// メニューバーの「ブックマーク」メニューを開く前に、ブックマークを並べ直す
    pub(crate) fn rebuild_bookmarks_menu(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        while menu.numberOfItems() > BOOKMARKS_MENU_FIXED_ITEMS {
            menu.removeItemAtIndex(BOOKMARKS_MENU_FIXED_ITEMS);
        }
        if let Some(toggle) = menu.itemAtIndex(0) {
            let bookmarked = self
                .current_page()
                .is_some_and(|(url, _)| library::is_bookmarked(&url));
            toggle.setTitle(&NSString::from_str(if bookmarked {
                "このページをブックマークから削除"
            } else {
                "このページをブックマークに追加"
            }));
        }
        let bookmarks = library::bookmarks();
        if bookmarks.is_empty() {
            let empty = NSMenuItem::new(mtm);
            empty.setTitle(&NSString::from_str("ブックマークはありません"));
            empty.setEnabled(false);
            menu.addItem(&empty);
            return;
        }
        for bookmark in bookmarks.into_iter().take(BOOKMARKS_MENU_LIMIT) {
            let title = if bookmark.title.is_empty() {
                bookmark.url.clone()
            } else {
                bookmark.title.clone()
            };
            // SAFETY: action（openBookmark:）は self が持つメソッド。項目は作ったばかりで、ほかから参照されていない
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&title),
                    Some(sel!(openBookmark:)),
                    &NSString::new(),
                )
            };
            // SAFETY: target は弱参照。self（WindowController）はウィンドウが閉じるまで一覧（registry）が持っている。representedObject は NSString で、openBookmark: が downcast で確かめて読む
            unsafe {
                item.setTarget(Some(self));
                item.setRepresentedObject(Some(&NSString::from_str(&bookmark.url)));
            }
            item.setToolTip(Some(&NSString::from_str(&bookmark.url)));
            item.setImage(Some(&default_favicon()));
            menu.addItem(&item);
        }
    }
}
