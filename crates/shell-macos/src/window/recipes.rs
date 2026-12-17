// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! エージェント・レシピの実行（中身は `crate::agent_recipes`）。
//!
//! 手で実行したら、エージェントのカラムでその会話を開く。決めた時刻の実行は裏で始め、
//! 返答が終わったときと、操作の確認を待っているときに macOS の通知を出す（押すとその会話を開く）。

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::{NSString, NSTimer};

use super::{WindowController, all_controllers};
use crate::agent::{self, SessionId};
use crate::agent_recipes::{self, LocalNow, Recipe};
use crate::cocoa::{menu_item, set_represented_object};

/// 決めた時刻と、実行中のレシピを確かめる間隔（秒）
const TICK_SECONDS: f64 = 5.0;

/// 返答が始まったことを確かめられないまま、終わったとみなすまでの時間
const START_TIMEOUT: Duration = Duration::from_secs(60);

/// 通知の本文に入れる、返答の最大の文字数
const NOTIFICATION_BODY_CHARS: usize = 120;

/// 裏で実行しているレシピ
struct Running {
    session: SessionId,
    name: String,
    started: Instant,
    /// 返答中になったのを見たか
    busy_seen: bool,
    /// 確認を待っていることを知らせたか
    approval_notified: bool,
}

thread_local! {
    static RUNNING: RefCell<Vec<Running>> = const { RefCell::new(Vec::new()) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

/// 決めた時刻の実行を確かめるタイマーを始める（起動したときに 1 回）
pub(crate) fn start_scheduler() {
    if STARTED.with(|s| s.replace(true)) {
        return;
    }
    let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
        run_due_recipes();
        check_running();
    });
    // SAFETY: メインスレッドのランループにタイマーを足すだけ。ブロックは 'static の値しか持たない
    let timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(TICK_SECONDS, true, &block)
    };
    // アプリが終わるまで動かし続ける
    std::mem::forget(timer);
}

/// 決めた時刻を過ぎて、まだその回を実行していないレシピを実行する（変数は既定値）
fn run_due_recipes() {
    let now = LocalNow::current();
    for recipe in agent_recipes::recipes() {
        let Some(slot) = recipe.schedule.slot(now) else {
            continue;
        };
        if recipe.last_slot == Some(slot) {
            continue;
        }
        agent_recipes::update(&recipe.id, |r| r.last_slot = Some(slot));
        // 印がない（作り直したなど）なら、次の回から
        if recipe.last_slot.is_some() {
            let prompt = agent_recipes::fill(&recipe.prompt, &[]);
            if let Some(session) = start_recipe(&recipe, &prompt) {
                RUNNING.with(|running| {
                    running.borrow_mut().push(Running {
                        session,
                        name: recipe.name.clone(),
                        started: Instant::now(),
                        busy_seen: false,
                        approval_notified: false,
                    });
                });
            }
        }
    }
}

/// 裏で実行しているレシピを確かめ、終わった・確認を待っているなら知らせる
fn check_running() {
    let sessions = agent::sessions();
    RUNNING.with(|running| {
        running.borrow_mut().retain_mut(|run| {
            if !sessions.iter().any(|s| s.id == run.session) {
                return false;
            }
            let busy = agent::is_busy(run.session);
            run.busy_seen |= busy;
            if agent::has_pending_approval(run.session) && !run.approval_notified {
                run.approval_notified = true;
                crate::notifications::notify_agent(
                    run.session.raw(),
                    &format!("レシピ「{}」", run.name),
                    "操作の確認を待っています。押すと会話を開きます。",
                );
            }
            let finished = !busy && (run.busy_seen || run.started.elapsed() > START_TIMEOUT);
            if finished {
                crate::notifications::notify_agent(
                    run.session.raw(),
                    &format!("レシピ「{}」が終わりました", run.name),
                    &last_reply(run.session),
                );
            }
            !finished
        });
    });
}

/// 会話の最後の返答（長ければ切る。なければ案内）
fn last_reply(session: SessionId) -> String {
    let transcript = agent::transcript_json(session);
    let reply = transcript
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .find(|item| item["kind"] == "assistant")
        .and_then(|item| item["text"].as_str())
        .map_or_default(|text| text.split_whitespace().collect::<Vec<_>>().join(" "));
    if reply.is_empty() {
        return "押すと会話を開きます。".to_owned();
    }
    if reply.chars().count() > NOTIFICATION_BODY_CHARS {
        format!(
            "{}…",
            reply
                .chars()
                .take(NOTIFICATION_BODY_CHARS)
                .collect::<String>()
        )
    } else {
        reply
    }
}

/// レシピの会話を作って依頼を送る（スペースがなければ None）
fn start_recipe(recipe: &Recipe, prompt: &str) -> Option<SessionId> {
    crate::space::get(&recipe.space)?;
    let session = agent::create_session(&recipe.space, recipe.kind)?;
    agent::send_prompt(session, prompt, &[]);
    Some(session)
}

/// 会話をエージェントのカラムで開き、そのウィンドウを前に出す（通知を押したときなど）
pub(crate) fn open_agent_session(session: SessionId) {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).activate();
    }
    crate::chat::reveal(session);
    for controller in all_controllers() {
        if controller.chat_visible()
            && controller
                .chat_panel()
                .is_some_and(|p| p.session() == Some(session))
            && let Some(window) = controller.ivars().window.get()
        {
            window.makeKeyAndOrderFront(None);
            break;
        }
    }
}

/// レシピを変えた。メニューバー・サイドバーの見出しの右クリック・設定の一覧を合わせる
pub(crate) fn recipes_changed() {
    if let Some(mtm) = MainThreadMarker::new() {
        crate::menu::refresh_recipes_menu(mtm);
    }
    for controller in all_controllers() {
        controller.refresh_settings_pane(super::settings_window::Pane::Agent);
        controller.refresh_tab_list();
    }
}

/// レシピを実行するメニューの項目（`space` を渡すと、そのスペースのものだけ）。
/// 項目の action は runRecipe:、representedObject はレシピの ID
pub(crate) fn fill_recipe_menu(menu: &NSMenu, space: Option<&str>, mtm: MainThreadMarker) {
    menu.removeAllItems();
    let recipes: Vec<Recipe> = agent_recipes::recipes()
        .into_iter()
        .filter(|r| space.is_none_or(|s| r.space == s))
        .collect();
    if recipes.is_empty() {
        let item = menu_item(mtm, "レシピはありません", None, "");
        item.setEnabled(false);
        menu.addItem(&item);
    }
    for recipe in recipes {
        let item = menu_item(mtm, &recipe.name, Some(objc2::sel!(runRecipe:)), "");
        set_represented_object(&item, &NSString::from_str(&recipe.id));
        menu.addItem(&item);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&menu_item(
        mtm,
        "レシピを管理…",
        Some(objc2::sel!(showRecipeSettings:)),
        "",
    ));
}

/// メニューの項目に入れたレシピの ID
pub(crate) fn recipe_id_of(item: &NSMenuItem) -> Option<String> {
    item.representedObject()
        .and_then(|object| object.downcast::<NSString>().ok())
        .map(|s| s.to_string())
}

impl WindowController {
    /// `id` のレシピを手で実行する。変数があれば値を尋ねてから、エージェントのカラムで会話を開く
    pub(crate) fn run_recipe(&self, id: &str) {
        let Some(recipe) = agent_recipes::recipes().into_iter().find(|r| r.id == id) else {
            return;
        };
        let variables = agent_recipes::variables(&recipe.prompt);
        if variables.is_empty() {
            self.start_recipe_now(&recipe, &recipe.prompt);
            return;
        }
        let this: Retained<Self> = objc2::Message::retain(self);
        let asked = recipe.clone();
        self.ask_recipe_variables(&asked, &variables, move |values| {
            let prompt = agent_recipes::fill(&recipe.prompt, &values);
            this.start_recipe_now(&recipe, &prompt);
        });
    }

    fn start_recipe_now(&self, recipe: &Recipe, prompt: &str) {
        if let Some(session) = start_recipe(recipe, prompt) {
            open_agent_session(session);
        } else {
            let alert = objc2_app_kit::NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str("レシピを実行できません"));
            alert.setInformativeText(&NSString::from_str(
                "レシピのスペースが見つからないか、エージェントを起動できませんでした。",
            ));
            self.present_alert_sheet(&alert, |_| {});
        }
    }
}
