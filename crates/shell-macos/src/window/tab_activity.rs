// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイドバーのタブの行に出す、動いていることを示す黄色い丸。
//!
//! 次のどれかのとき、閉じるボタンの位置（カーソルが乗っていないので閉じるボタンを出していない）に、
//! ゆっくり点滅する黄色い丸を出す。
//! - エージェントがそのタブを操作している
//! - そのタブの会話でエージェントが返答している
//! - そのタブのターミナルの中のプログラム（Claude Code など）が、動いていると報告している（OSC 9;4）
//!
//! スペースの見出しの右端（たたむ矢印の左）にも、そのスペースのターミナルの中のプログラムが動いていると
//! 報告しているあいだ、同じ丸を出す。
//!
//! 「視差効果を減らす」が入っていれば点滅させない。

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadOnly, msg_send};
use objc2_app_kit::{NSBox, NSBoxType, NSColor, NSTitlePosition, NSView, NSWorkspace};
use objc2_foundation::{NSNumber, NSSize, NSString};

use super::{Tab, WindowController};
use crate::agent;

/// 丸の直径
const BUSY_DOT_SIZE: f64 = 7.0;

/// 点滅の片道の時間（秒。明るい → 暗い）
const BUSY_BLINK_DURATION: f64 = 0.8;

/// 点滅でいちばん暗くしたときの不透明度
const BUSY_BLINK_MIN_OPACITY: f64 = 0.25;

/// 点滅のアニメーションの名前（レイヤーに付けるときの鍵）
const BUSY_BLINK_KEY: &str = "noctisBusyBlink";

/// スペースの見出しの丸と、たたむ矢印の間
const HEADER_BUSY_DOT_GAP: f64 = 6.0;

/// 黄色い丸を作り、閉じるボタン `close` と同じ位置に置く（隠しておく）
pub(super) fn make_busy_dot(content: &NSView, close: &NSView) -> Retained<NSBox> {
    let dot = new_busy_dot(content);
    for constraint in [
        dot.centerXAnchor()
            .constraintEqualToAnchor(&close.centerXAnchor()),
        dot.centerYAnchor()
            .constraintEqualToAnchor(&close.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    dot
}

/// スペースの見出しの黄色い丸を作り、たたむ矢印 `chevron` のすぐ左に置く（隠しておく）
pub(super) fn make_header_busy_dot(content: &NSView, chevron: &NSView) -> Retained<NSBox> {
    let dot = new_busy_dot(content);
    for constraint in [
        dot.trailingAnchor()
            .constraintEqualToAnchor_constant(&chevron.leadingAnchor(), -HEADER_BUSY_DOT_GAP),
        dot.centerYAnchor()
            .constraintEqualToAnchor(&chevron.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    dot
}

/// 黄色い丸（大きさだけ決め、位置は呼ぶ側で決める）
fn new_busy_dot(content: &NSView) -> Retained<NSBox> {
    let dot = NSBox::new(content.mtm());
    dot.setBoxType(NSBoxType::Custom);
    dot.setTitlePosition(NSTitlePosition::NoTitle);
    dot.setBorderWidth(0.0);
    dot.setCornerRadius(BUSY_DOT_SIZE / 2.0);
    dot.setFillColor(&NSColor::systemYellowColor());
    dot.setContentViewMargins(NSSize::new(0.0, 0.0));
    dot.setTranslatesAutoresizingMaskIntoConstraints(false);
    dot.setHidden(true);
    // 丸は閉じるボタンを隠しているときだけ出す（カーソルが乗ると隠す）ので、閉じるボタンの操作を妨げない
    dot.setWantsLayer(true);
    content.addSubview(&dot);
    for constraint in [
        dot.widthAnchor().constraintEqualToConstant(BUSY_DOT_SIZE),
        dot.heightAnchor().constraintEqualToConstant(BUSY_DOT_SIZE),
    ] {
        constraint.setActive(true);
    }
    dot
}

/// 丸を出す・隠す。出すときは点滅を始める（視差効果を減らすなら点滅させない）
pub(super) fn show_busy_dot(dot: &NSBox, busy: bool) {
    if dot.isHidden() != busy {
        return;
    }
    dot.setHidden(!busy);
    let Some(layer) = dot.layer() else {
        return;
    };
    let key = NSString::from_str(BUSY_BLINK_KEY);
    if !busy || NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
        // SAFETY: CALayer の removeAnimationForKey: に NSString を渡すだけ
        let () = unsafe { msg_send![&*layer, removeAnimationForKey: &*key] };
        return;
    }
    let Some(class) = AnyClass::get(c"CABasicAnimation") else {
        return;
    };
    let path = NSString::from_str("opacity");
    // SAFETY: CABasicAnimation のクラスメソッドと設定のメソッドを、決まった型の引数で呼ぶだけ。
    // 作ったアニメーションは addAnimation:forKey: でレイヤーが写しを持つ
    unsafe {
        let animation: Retained<AnyObject> = msg_send![class, animationWithKeyPath: &*path];
        let from = NSNumber::new_f64(1.0);
        let to = NSNumber::new_f64(BUSY_BLINK_MIN_OPACITY);
        let () = msg_send![&*animation, setFromValue: &*from];
        let () = msg_send![&*animation, setToValue: &*to];
        let () = msg_send![&*animation, setDuration: BUSY_BLINK_DURATION];
        let () = msg_send![&*animation, setAutoreverses: true];
        let () = msg_send![&*animation, setRepeatCount: f32::INFINITY];
        let () = msg_send![&*layer, addAnimation: &*animation, forKey: &*key];
    }
}

/// タブでエージェントやターミナルが動いているか
pub(super) fn tab_busy(tab: &Tab) -> bool {
    tab.agent_operated
        || tab
            .chat_session
            .as_deref()
            .and_then(agent::session_for_key)
            .is_some_and(agent::is_busy)
        || tab.terminal.as_ref().is_some_and(|view| view.is_working())
}

impl WindowController {
    /// すべてのタブの行の黄色い丸（と閉じるボタン）を、いまの動きに合わせる
    pub(crate) fn refresh_busy_dots(&self) {
        let tabs = self.ivars().tabs.borrow();
        let rows = self.ivars().tab_rows.borrow();
        for (tab, row) in tabs.iter().zip(rows.iter()) {
            self.refresh_row_close(tab, row);
        }
        drop((tabs, rows));
        self.refresh_space_busy_dots();
        self.refresh_strip_busy();
    }
}
