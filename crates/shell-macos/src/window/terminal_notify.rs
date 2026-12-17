// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ターミナルの長いコマンドが終わったときの通知。
//!
//! シェル統合（libghostty）がコマンドの終わりを知らせたら、`NOTIFY_AFTER` 以上かかっていて、
//! そのターミナルを見ていない（スペースやタブが違う、ターミナルを閉じている、noctis が裏にある）ときだけ
//! macOS の通知を出す。押すと、そのウィンドウ・タブ・ターミナルを出す。
//! プライベートウィンドウのターミナルでは出さない（通知センターに履歴を残さないため）。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadMarker};
use objc2_app_kit::NSApplication;

use super::{TabId, WindowController, all_controllers};
use crate::terminal::TerminalView;
use crate::ui::is_same_object;

/// 通知する、コマンドにかかった時間の下限
const NOTIFY_AFTER: Duration = Duration::from_secs(10);

/// ターミナルがウィンドウのどこにあるか
enum Place {
    /// タブのターミナル
    Tab(TabId),
    /// スペースの `index` 番目のターミナル
    Space { space: String, index: usize },
}

thread_local! {
    /// 通知の番号ごとの、通知したターミナル（押したときに出すため。閉じたものは引けない）
    static NOTIFIED: RefCell<HashMap<u64, Weak<TerminalView>>> = RefCell::new(HashMap::new());
    static SERIAL: Cell<u64> = const { Cell::new(0) };
}

/// コマンドが終わった（`exit_code` は分からなければ負）
pub(crate) fn terminal_command_finished(view: &TerminalView, exit_code: i16, duration: Duration) {
    if duration < NOTIFY_AFTER || watched(view) {
        return;
    }
    let Some((controller, place)) = locate(view) else {
        return;
    };
    if controller.is_private() {
        return;
    }
    let title = if exit_code > 0 {
        format!("コマンドが失敗しました（終了コード {exit_code}）")
    } else {
        "コマンドが終わりました".to_owned()
    };
    let body = format!("{}・{}", place_name(&controller, &place), elapsed(duration));
    let serial = SERIAL.with(|s| {
        s.set(s.get() + 1);
        s.get()
    });
    NOTIFIED.with(|n| {
        let mut notified = n.borrow_mut();
        notified.retain(|_, weak| weak.load().is_some());
        notified.insert(serial, Weak::from(view));
    });
    crate::notifications::notify_terminal(serial, &title, &body);
}

/// 通知を押した。そのターミナルを出す
pub(crate) fn open_notified_terminal(serial: u64) {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).activate();
    }
    let Some(view) = NOTIFIED.with(|n| n.borrow().get(&serial).and_then(Weak::load)) else {
        return;
    };
    let Some((controller, place)) = locate(&view) else {
        return;
    };
    if let Some(window) = controller.window() {
        window.makeKeyAndOrderFront(None);
    }
    match place {
        Place::Tab(id) => {
            controller.activate_tab(id);
            controller.select_terminal(None);
        }
        Place::Space { space, index } => controller.show_space_terminal_of(&space, index),
    }
}

/// いま見えているか（noctis が前面で、ターミナルのウィンドウがキーウィンドウで、ターミナルが隠れていない）
fn watched(view: &TerminalView) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    NSApplication::sharedApplication(mtm).isActive()
        && view.window().is_some_and(|w| w.isKeyWindow())
        && !view.isHiddenOrHasHiddenAncestor()
}

/// ターミナルを持つウィンドウと、その中の場所
fn locate(view: &TerminalView) -> Option<(Retained<WindowController>, Place)> {
    for controller in all_controllers() {
        let ivars = controller.ivars();
        let tab = ivars
            .tabs
            .borrow()
            .iter()
            .find(|t| {
                t.terminal
                    .as_ref()
                    .is_some_and(|v| is_same_object(&**v, view))
            })
            .map(|t| t.id);
        if let Some(id) = tab {
            return Some((controller, Place::Tab(id)));
        }
        let space = ivars
            .space_terminals
            .borrow()
            .iter()
            .find_map(|(space, entry)| {
                entry
                    .views
                    .iter()
                    .position(|v| is_same_object(&**v, view))
                    .map(|index| (space.clone(), index))
            });
        if let Some((space, index)) = space {
            return Some((controller, Place::Space { space, index }));
        }
    }
    None
}

/// 通知の本文に出す、ターミナルの名前
fn place_name(controller: &WindowController, place: &Place) -> String {
    match place {
        Place::Tab(id) => {
            let title = controller
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| t.id == *id)
                .map_or_default(super::sidebar_widgets::tab_title);
            format!("タブ「{title}」のターミナル")
        }
        Place::Space { space, .. } => {
            let name = crate::space::get(space).map_or_default(|s| s.name);
            format!("スペース「{name}」のターミナル")
        }
    }
}

/// かかった時間（「2 分 5 秒」など）
fn elapsed(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match (seconds / 3600, seconds % 3600 / 60, seconds % 60) {
        (0, 0, s) => format!("{s} 秒"),
        (0, m, s) => format!("{m} 分 {s} 秒"),
        (h, m, _) => format!("{h} 時間 {m} 分"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_elapsed() {
        assert_eq!(elapsed(Duration::from_secs(12)), "12 秒");
        assert_eq!(elapsed(Duration::from_secs(125)), "2 分 5 秒");
        assert_eq!(elapsed(Duration::from_secs(3 * 3600 + 61)), "3 時間 1 分");
    }
}
