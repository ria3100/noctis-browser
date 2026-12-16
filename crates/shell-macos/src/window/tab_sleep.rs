// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 使っていないタブのスリープ。
//!
//! しばらく表示していないタブのページを閉じてメモリを空け、次に表示したときに読み込み直す
//! （起動時に復元したまま読み込んでいないタブと同じ状態にする。戻る / 進むの履歴は残る）。
//! 表示中・並べて表示中・エージェントが操作中・音が鳴っているタブはスリープしない。
//! 設定で切り替えられ、タブの右クリックからすぐにスリープすることもできる。

use std::time::{Duration, Instant};

use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2_foundation::{NSString, NSTimer, NSUserDefaults};
use url::Url;

use super::tabs::snapshot_tab;
use super::{TabId, WindowController, all_controllers};

/// 設定「使っていないタブをスリープ」（NSUserDefaults のキー。保存していなければ有効）
const DEFAULTS_ENABLED: &str = "TabSleep";

/// 表示しなくなってからスリープするまでの時間
const SLEEP_AFTER: Duration = Duration::from_mins(30);

/// スリープするタブを探す間隔（秒）
const CHECK_INTERVAL: f64 = 60.0;

/// 使っていないタブをスリープするか
pub(crate) fn enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(enabled: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(enabled, &NSString::from_str(DEFAULTS_ENABLED));
}

/// 一定の間隔で、使っていないタブを探してスリープする（起動したときに 1 回呼ぶ）
pub(crate) fn start() {
    let block = block2::RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| {
        // 古くなった翻訳の訳文も、ここで忘れる（メモリを使い続けないため）
        crate::agent::translate::forget_expired();
        if enabled() {
            for controller in all_controllers() {
                controller.sleep_idle_tabs();
            }
        }
    });
    // タイマーは実行ループが持つので、戻り値は持っておかなくてよい
    // SAFETY: 繰り返すタイマーに、メインスレッドで呼ばれるブロックを渡すだけ（ブロックはタイマーが持つ）
    let _: Retained<NSTimer> = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(CHECK_INTERVAL, true, &block)
    };
}

impl WindowController {
    /// タブを表示した（または表示をやめた）時刻を記録する
    pub(super) fn touch_tab(&self, id: TabId) {
        if let Some(tab) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == id)
        {
            tab.last_active = Instant::now();
        }
    }

    /// しばらく表示していないタブをスリープする
    fn sleep_idle_tabs(&self) {
        let active = self.ivars().active_tab.get();
        let partner = self.split_partner();
        let idle: Vec<TabId> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|tab| {
                Some(tab.id) != active
                    && Some(tab.id) != partner
                    && tab.pending.is_none()
                    && tab.last_active.elapsed() >= SLEEP_AFTER
            })
            .map(|tab| tab.id)
            .collect();
        for id in idle {
            self.sleep_tab(id);
        }
    }

    /// スリープできるタブか（表示中・並べて表示中・エージェントが操作中・音が鳴っている・もうスリープしているタブは不可）
    pub(crate) fn can_sleep_tab(&self, id: TabId) -> bool {
        if Some(id) == self.ivars().active_tab.get() || Some(id) == self.split_partner() {
            return false;
        }
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .is_some_and(|tab| {
                tab.pending.is_none()
                    && !tab.agent_operated
                    && tab.responsive.is_none()
                    && !crate::webkit::is_playing_audio(&tab.web_view)
            })
    }

    /// タブをスリープする（ページを閉じ、次に表示したときに読み込み直す）
    pub(crate) fn sleep_tab(&self, id: TabId) {
        if !self.can_sleep_tab(id) {
            return;
        }
        let web_view = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == id) else {
                return;
            };
            // 空のページ（about:blank）は残すものがないのでスリープしない
            let Some(saved) = snapshot_tab(tab) else {
                return;
            };
            tab.pending = Some(saved);
            tab.web_view.clone()
        };
        if let Ok(blank) = Url::parse("about:blank") {
            crate::webkit::load(&web_view, &blank);
        }
        self.refresh_tab_list();
    }
}
