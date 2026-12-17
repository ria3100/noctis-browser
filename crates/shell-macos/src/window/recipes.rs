// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Running agent recipes (definitions live in `crate::agent_recipes`).
//!
//! Manual runs open the conversation in the agent column. Scheduled runs start in the background
//! and post a macOS notification when the reply finishes or an approval is pending.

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

/// Interval in seconds for checking schedules and running recipes.
const TICK_SECONDS: f64 = 5.0;

/// A run is treated as finished if it is never seen busy within this time.
const START_TIMEOUT: Duration = Duration::from_secs(60);

const NOTIFICATION_BODY_CHARS: usize = 120;

/// A recipe running in the background.
struct Running {
    session: SessionId,
    name: String,
    started: Instant,
    busy_seen: bool,
    approval_notified: bool,
}

thread_local! {
    static RUNNING: RefCell<Vec<Running>> = const { RefCell::new(Vec::new()) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

/// Called once at launch.
pub(crate) fn start_scheduler() {
    if STARTED.with(|s| s.replace(true)) {
        return;
    }
    let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
        run_due_recipes();
        check_running();
    });
    // SAFETY: Adds a timer to the main run loop; the block captures only 'static values.
    let timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(TICK_SECONDS, true, &block)
    };
    // Runs until the app quits.
    std::mem::forget(timer);
}

/// Runs recipes whose scheduled slot has passed and not yet run, with default variable values.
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
        // Without a previous slot mark (e.g. a recreated recipe), start from the next slot.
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
                    &tr!("recipes-notification-title", name = run.name.as_str()),
                    &tr!("recipes-notification-approval"),
                );
            }
            let finished = !busy && (run.busy_seen || run.started.elapsed() > START_TIMEOUT);
            if finished {
                crate::notifications::notify_agent(
                    run.session.raw(),
                    &tr!("recipes-notification-finished", name = run.name.as_str()),
                    &last_reply(run.session),
                );
            }
            !finished
        });
    });
}

/// The conversation's last reply, truncated; a hint when there is none.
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
        return tr!("recipes-notification-open");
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

/// Returns `None` if the recipe's space no longer exists.
fn start_recipe(recipe: &Recipe, prompt: &str) -> Option<SessionId> {
    crate::space::get(&recipe.space)?;
    let session = agent::create_session(&recipe.space, recipe.kind)?;
    agent::send_prompt(session, prompt, &[]);
    Some(session)
}

/// Opens the conversation in the agent column and brings its window to the front.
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

/// Refreshes the menu bar, the sidebar header context menu and the settings list.
pub(crate) fn recipes_changed() {
    if let Some(mtm) = MainThreadMarker::new() {
        crate::menu::refresh_recipes_menu(mtm);
    }
    for controller in all_controllers() {
        controller.refresh_settings_pane(super::settings_window::Pane::Agent);
        controller.refresh_tab_list();
    }
}

/// Fills `menu` with recipes (only those of `space` when given). Items use the runRecipe:
/// action with the recipe ID as representedObject.
pub(crate) fn fill_recipe_menu(menu: &NSMenu, space: Option<&str>, mtm: MainThreadMarker) {
    menu.removeAllItems();
    let recipes: Vec<Recipe> = agent_recipes::recipes()
        .into_iter()
        .filter(|r| space.is_none_or(|s| r.space == s))
        .collect();
    if recipes.is_empty() {
        let item = menu_item(mtm, &tr!("recipes-menu-none"), None, "");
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
        &tr!("recipes-menu-manage"),
        Some(objc2::sel!(showRecipeSettings:)),
        "",
    ));
}

pub(crate) fn recipe_id_of(item: &NSMenuItem) -> Option<String> {
    item.representedObject()
        .and_then(|object| object.downcast::<NSString>().ok())
        .map(|s| s.to_string())
}

impl WindowController {
    /// Asks for variable values first if the prompt has any.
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
            alert.setMessageText(&NSString::from_str(&tr!("recipes-run-failed")));
            alert.setInformativeText(&NSString::from_str(&tr!("recipes-run-failed-message")));
            self.present_alert_sheet(&alert, |_| {});
        }
    }
}
