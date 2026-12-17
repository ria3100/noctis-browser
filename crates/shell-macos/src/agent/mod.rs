// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! AI エージェント統合（Agent Integration Layer）のうち、アプリ側の部分。
//!
//! - セッション: 1 つの会話。作るときに 1 つのスペースに固定し、変えられない
//! - `server`: エージェントが起動する中継（`noctis-agent`）からの接続を受けるソケット
//! - `exec`: ツールの実行（メインスレッドで、セッションのスペースの中だけ）
//! - `process`: エージェント（Claude Code・agy）のプロセスの起動と入出力
//!
//! 中継はトークンだけを送る。どのスペースを触るかは、トークンからこちらが決める。

pub(crate) mod client_config;
pub(crate) mod clients;
mod devtools;
mod exec;
mod inspect;
mod process;
mod requests;
mod server;
pub(crate) mod translate;

use std::cell::{Cell, RefCell};
use std::io::Read;

use block2::RcBlock;
use noctis_agent::adapter::{AgentEvent, AgentKind, ModelSettings, ToolStatus, uuid_v4};
use noctis_agent::scope::{SessionScope, TabKey};
use noctis_agent::transcript::{Approval, Change, Item, NoticeLevel, Transcript};
use objc2_foundation::NSOperationQueue;
use serde_json::{Value, json};

/// セッションの ID（起動している間だけ一意。1 から）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SessionId(u64);

impl SessionId {
    pub(crate) fn raw(self) -> u64 {
        self.0
    }

    pub(crate) fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// 1 つの会話
#[expect(
    clippy::struct_excessive_bools,
    reason = "返答中・確認なし・再起動待ち・ターミナル用は、別々に変わる状態"
)]
pub(crate) struct Session {
    pub(crate) id: SessionId,
    /// 保存に使う ID（UUID。セッションのフォルダの名前にもする）
    key: String,
    kind: AgentKind,
    scope: SessionScope,
    endpoint: Endpoint,
    /// 作った時刻（UNIX 時間の秒）
    created: i64,
    /// エージェント側の会話の ID（一度でも始まっていれば Some。次に起動するときは続きから）
    conversation: Option<String>,
    /// 動いているエージェント（止まっていれば None。次の発言で起動し直す）
    agent: Option<process::Running>,
    /// 返答の途中か
    busy: bool,
    /// 最後に使ったタブ（tab を省いたときに使う）
    last_tab: Option<TabKey>,
    transcript: Transcript,
    /// 確認せずに操作してよいか（セッションごとにユーザーが選ぶ）
    auto_approve: bool,
    /// 選んだモデルと思考の深さ
    settings: ModelSettings,
    /// モデルを変えたので、返答が終わったら Claude Code を起動し直す
    restart_after_turn: bool,
    /// このセッションが操作中のタブ（ほかのセッションは操作できない。返答が終わったら外す）
    locked_tabs: Vec<TabKey>,
    /// 答えを待っている操作の確認（ID と、答えを受け取る関数）
    approvals: Vec<(String, ApprovalReply)>,
    next_approval: u64,
    /// スペースのターミナルの中のエージェントがつなぐセッションか（外部のエージェント。スペースに 1 つ）
    terminal: bool,
}

impl Session {
    /// セッションのスペースの ID
    pub(crate) fn space(&self) -> &str {
        self.scope.space()
    }
}

/// 画面に出すセッションの情報
#[derive(Debug, Clone)]
pub(crate) struct SessionSummary {
    pub(crate) id: SessionId,
    pub(crate) space: String,
    pub(crate) kind: AgentKind,
    /// 最初の発言（まだなければ空）
    pub(crate) title: String,
}

/// 画面に伝える変化
#[derive(Debug, Clone, Copy)]
pub(crate) enum Update {
    /// 履歴の項目が増えた・変わった
    Changed(SessionId, Change),
    /// 履歴をすべて描き直す（/clear）
    Reset(SessionId),
    /// 返答中かどうかが変わった
    State(SessionId),
    /// セッションの一覧（数・題名）が変わった
    List,
}

thread_local! {
    /// 開いているセッション（メインスレッドだけで使う）
    static SESSIONS: RefCell<Vec<Session>> = const { RefCell::new(Vec::new()) };
    static LAST_SESSION_ID: Cell<u64> = const { Cell::new(0) };
    static OBSERVER: RefCell<Option<Observer>> = const { RefCell::new(None) };
}

/// 中継に渡す接続先（ソケットのパスとトークン）
pub(crate) struct Endpoint {
    pub(crate) socket: std::path::PathBuf,
    pub(crate) token: String,
}

/// 変化を受け取る関数（チャットの画面が登録する）
type Observer = Box<dyn Fn(Update)>;

/// 変化を受け取る関数を登録する
pub(crate) fn set_observer(observer: impl Fn(Update) + 'static) {
    OBSERVER.with(|cell| *cell.borrow_mut() = Some(Box::new(observer)));
}

fn notify(update: Update) {
    OBSERVER.with(|cell| {
        if let Some(observer) = cell.borrow().as_ref() {
            observer(update);
        }
    });
}

/// `space` に固定したセッションを作る。ソケットを開けなければ None
pub(crate) fn create_session(space: &str, kind: AgentKind) -> Option<SessionId> {
    create_session_for(space, kind, false)
}

fn create_session_for(space: &str, kind: AgentKind, terminal: bool) -> Option<SessionId> {
    let key = uuid_v4(random_bytes()?);
    let id = insert_session(SavedSession {
        key,
        space: space.to_owned(),
        kind,
        created: crate::library::now(),
        conversation: None,
        transcript: Transcript::default(),
        auto_approve: false,
        settings: ModelSettings::default(),
        token: None,
        terminal,
    })?;
    save(id);
    notify(Update::List);
    Some(id)
}

/// 保存しておいたセッション
struct SavedSession {
    key: String,
    space: String,
    kind: AgentKind,
    created: i64,
    conversation: Option<String>,
    transcript: Transcript,
    auto_approve: bool,
    settings: ModelSettings,
    /// 外部のエージェントのトークン（外部のエージェントの設定に書くので、起動し直しても変えない）
    token: Option<String>,
    /// スペースのターミナルの中のエージェントがつなぐセッションか
    terminal: bool,
}

fn insert_session(saved: SavedSession) -> Option<SessionId> {
    let socket = server::start()?;
    let id = SessionId(LAST_SESSION_ID.with(|last| {
        last.set(last.get() + 1);
        last.get()
    }));
    let token = match saved.token {
        Some(token) => token,
        None => random_token()?,
    };
    server::allow(&token, id);
    SESSIONS.with(|sessions| {
        sessions.borrow_mut().push(Session {
            id,
            key: saved.key,
            kind: saved.kind,
            scope: SessionScope::new(saved.space),
            endpoint: Endpoint { socket, token },
            created: saved.created,
            conversation: saved.conversation,
            agent: None,
            busy: false,
            last_tab: None,
            transcript: saved.transcript,
            auto_approve: saved.auto_approve,
            settings: saved.settings,
            restart_after_turn: false,
            locked_tabs: Vec::new(),
            approvals: Vec::new(),
            next_approval: 0,
            terminal: saved.terminal,
        });
    });
    Some(id)
}

/// 前回のセッションを読み込む（起動したとき）。消えたスペースのものは消す。
/// 設定に noctis を登録した外部のエージェントがいつでもつなげるよう、ソケットもここで開く
pub(crate) fn load_sessions() {
    server::start();
    if crate::profile::is_temporary() {
        return;
    }
    let Some(root) = process::sessions_root() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    let mut saved: Vec<SavedSession> = entries
        .flatten()
        .filter_map(|entry| read_saved(&entry.path()))
        .collect();
    saved.sort_by_key(|s| s.created);
    let spaces: Vec<String> = crate::space::all().into_iter().map(|w| w.id).collect();
    for session in saved {
        if spaces.contains(&session.space) {
            insert_session(session);
        } else {
            process::remove_data(&session.key, session.kind, session.conversation.as_deref());
        }
    }
}

fn read_saved(dir: &std::path::Path) -> Option<SavedSession> {
    let meta: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("session.json")).ok()?).ok()?;
    let chat: Value = std::fs::read_to_string(dir.join("chat.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let key = meta["key"].as_str()?.to_owned();
    // フォルダの名前と中身が違うものは読まない
    if dir.file_name()?.to_str()? != key {
        return None;
    }
    Some(SavedSession {
        key,
        // 改称（ワークスペース → スペース）の前に保存したものは workspace のキーにある
        space: meta["space"]
            .as_str()
            .or_else(|| meta["workspace"].as_str())?
            .to_owned(),
        kind: AgentKind::from_key(meta["kind"].as_str()?)?,
        created: meta["created"].as_i64().unwrap_or_default(),
        conversation: meta["conversation"].as_str().map(str::to_owned),
        transcript: Transcript::from_json(&chat),
        auto_approve: meta["auto_approve"] == true,
        settings: ModelSettings {
            model: meta["model"].as_str().map(str::to_owned),
            effort: meta["effort"].as_str().map(str::to_owned),
            delegate: meta["delegate"] == true,
        },
        token: meta["token"]
            .as_str()
            .filter(|t| t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit()))
            .map(str::to_owned),
        terminal: meta["terminal"] == true,
    })
}

/// セッションを保存する（一時プロファイルでは保存しない）
fn save(id: SessionId) {
    if crate::profile::is_temporary() {
        return;
    }
    with_session(id, |session| {
        let mut meta = json!({
            "key": session.key,
            "space": session.space(),
            "kind": session.kind.key(),
            "created": session.created,
            "conversation": session.conversation,
            "auto_approve": session.auto_approve,
            "model": session.settings.model,
            "effort": session.settings.effort,
            "delegate": session.settings.delegate,
        });
        if session.kind == AgentKind::External {
            meta["token"] = json!(session.endpoint.token);
        }
        if session.terminal {
            meta["terminal"] = json!(true);
        }
        process::write_session_files(
            &session.key,
            &meta.to_string(),
            &session.transcript.to_json().to_string(),
        );
    });
}

/// セッションの保存に使う ID（タブと会話の結び付きを保存するときに使う）
pub(crate) fn session_key(id: SessionId) -> Option<String> {
    SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.key.clone())
    })
}

/// 保存に使う ID のセッション（消したセッションなら None）
pub(crate) fn session_for_key(key: &str) -> Option<SessionId> {
    SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.id)
    })
}

/// すべてのセッション（作った順）
pub(crate) fn sessions() -> Vec<SessionSummary> {
    SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .map(|s| SessionSummary {
                id: s.id,
                space: s.space().to_owned(),
                kind: s.kind,
                title: s
                    .transcript
                    .first_user_text()
                    .unwrap_or_default()
                    .to_owned(),
            })
            .collect()
    })
}

/// セッションの履歴（JSON の配列）
pub(crate) fn transcript_json(id: SessionId) -> Value {
    with_session(id, |s| s.transcript.to_json()).unwrap_or(Value::Null)
}

/// 履歴の 1 項目（JSON）
pub(crate) fn item_json(id: SessionId, index: usize) -> Value {
    with_session(id, |s| s.transcript.items().get(index).map(Item::to_json))
        .flatten()
        .unwrap_or(Value::Null)
}

/// 返答の途中か
pub(crate) fn is_busy(id: SessionId) -> bool {
    with_session(id, |s| s.busy).unwrap_or(false)
}

/// 操作の確認に答えるのを待っているか
pub(crate) fn has_pending_approval(id: SessionId) -> bool {
    with_session(id, |s| !s.approvals.is_empty()).unwrap_or(false)
}

/// ユーザーの発言を送る。エージェントが止まっていれば起動する（会話があれば続きから）。
/// `tabs` は添付したタブ（セッションのスペースのものだけを、識別子と題名・URL でエージェントに伝える）
pub(crate) fn send_prompt(id: SessionId, text: &str, tabs: &[TabKey]) {
    if with_session(id, |s| s.kind == AgentKind::External).unwrap_or(true) {
        return;
    }
    let attached: Vec<exec::AttachedTab> = tabs
        .iter()
        .filter_map(|key| exec::attach(id, *key))
        .collect();
    let first = with_session(id, |s| s.transcript.is_empty()).unwrap_or(false);
    let change = with_session(id, |s| {
        s.transcript.push(Item::User {
            text: text.to_owned(),
            tabs: attached.iter().map(|t| t.title.clone()).collect(),
        })
    });
    let prompt = exec::prompt_with_tabs(text, &attached);
    let text = prompt.as_str();
    if let Some(change) = change {
        notify(Update::Changed(id, change));
    }
    let error = with_session(id, |session| {
        if session.agent.is_none() {
            let (conversation, resume) = match &session.conversation {
                Some(conversation) => (conversation.clone(), true),
                // Claude Code は会話の ID をこちらで決める（あとで記録を消すため）
                None => (uuid_v4(random_bytes()?), false),
            };
            match process::spawn(
                id,
                session.kind,
                &session.key,
                &session.endpoint,
                &conversation,
                resume,
                &session.settings,
            ) {
                Ok(running) => session.agent = Some(running),
                Err(error) => return Some(error),
            }
        }
        let running = session.agent.as_mut()?;
        process::prompt(running, text);
        session.busy = true;
        None
    })
    .flatten();
    notify(Update::State(id));
    if first {
        notify(Update::List);
    }
    save(id);
    if let Some(error) = error {
        agent_event(id, &AgentEvent::Error(error));
    }
}

/// 返答を止める
pub(crate) fn cancel(id: SessionId) {
    with_session(id, |session| {
        if let Some(running) = &mut session.agent {
            process::cancel(running);
        }
    });
}

/// エージェントからの知らせ（メインスレッド）。セッションの状態と履歴を進めてから画面に伝える
fn agent_event(id: SessionId, event: &AgentEvent) {
    let result = with_session(id, |session| {
        let mut state_changed = false;
        match event {
            AgentEvent::Ready { conversation } => session.conversation = Some(conversation.clone()),
            AgentEvent::TurnEnd { .. } | AgentEvent::Error(_) => {
                state_changed = session.busy;
                session.busy = false;
            }
            _ => {}
        }
        (session.transcript.apply(event), state_changed)
    });
    let Some((change, state_changed)) = result else {
        return;
    };
    if let Some(change) = change {
        notify(Update::Changed(id, change));
    }
    if state_changed {
        notify(Update::State(id));
    }
    if matches!(event, AgentEvent::TurnEnd { .. } | AgentEvent::Error(_)) {
        finish_turn(id);
    }
    if matches!(
        event,
        AgentEvent::Ready { .. } | AgentEvent::TurnEnd { .. } | AgentEvent::Error(_)
    ) {
        save(id);
    }
}

/// 操作の確認の答えを受け取る関数（許可したら true）
type ApprovalReply = Box<dyn FnOnce(bool)>;

/// 返答が終わった: 操作中のタブを外し、答えを待っている確認は許可しなかったことにする
fn finish_turn(id: SessionId) {
    let (tabs, approvals) = with_session(id, |s| {
        if std::mem::take(&mut s.restart_after_turn) {
            stop_agent(s);
        }
        (
            std::mem::take(&mut s.locked_tabs),
            std::mem::take(&mut s.approvals),
        )
    })
    .unwrap_or_default();
    for key in tabs {
        exec::set_operating(key, false);
    }
    for (approval, done) in approvals {
        set_approval_state(id, &approval, Approval::Denied);
        done(false);
    }
}

/// タブを操作するために押さえる。ほかのセッションが操作中なら断る
fn lock_tab(id: SessionId, key: TabKey) -> Result<(), String> {
    let taken = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .any(|s| s.id != id && s.locked_tabs.contains(&key))
    });
    if taken {
        return Err(
            "another chat is operating this tab right now; use a different tab or open a new one"
                .into(),
        );
    }
    let newly = with_session(id, |s| {
        if s.locked_tabs.contains(&key) {
            false
        } else {
            s.locked_tabs.push(key);
            true
        }
    })
    .unwrap_or(false);
    if newly {
        exec::set_operating(key, true);
    }
    Ok(())
}

/// エージェントがタブを閉じる前に、押さえていたタブと識別子を外す
fn release_closed_tab(id: SessionId, key: TabKey) {
    with_session(id, |s| {
        s.locked_tabs.retain(|k| *k != key);
        s.scope.forget(key);
        if s.last_tab == Some(key) {
            s.last_tab = None;
        }
    });
}

/// ユーザーがタブをクリック・入力した。そのタブを操作中のエージェントを止めて、チャットに知らせる
pub(crate) fn user_interacted(key: TabKey) {
    let id = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .find(|s| s.locked_tabs.contains(&key))
            .map(|s| s.id)
    });
    let Some(id) = id else { return };
    let busy = is_busy(id);
    finish_turn(id);
    if busy {
        cancel(id);
        let change = with_session(id, |s| {
            s.transcript.push(Item::Notice {
                level: NoticeLevel::Info,
                text: "操作中のタブを触ったため、エージェントを止めました。続けるときはメッセージを送ってください。".into(),
            })
        });
        if let Some(change) = change {
            notify(Update::Changed(id, change));
        }
        save(id);
    }
}

/// サイトでの操作の確認。確認なしでよいか、サイトに許可済みならすぐ `done(true)`、
/// 許可しないと記録してあれば `done(false)`、どちらでもなければチャットで尋ねて答えを待つ
fn request_approval(
    id: SessionId,
    tool: &str,
    site: Option<&str>,
    reason: Option<String>,
    done: ApprovalReply,
) {
    let Some((space, auto)) = with_session(id, |s| (s.space().to_owned(), s.auto_approve)) else {
        done(false);
        return;
    };
    // 取り消せない操作などの恐れがあれば、確認しない設定やサイトの許可があっても、この 1 回を尋ねる
    if let Some(reason) = reason {
        ask_approval(id, tool, site.unwrap_or_default(), Some(reason), done);
        return;
    }
    // 白紙のページなど、守るサイトがないときは尋ねない
    let Some(site) = site else {
        done(true);
        return;
    };
    let permission = crate::site_permissions::Permission::AgentActions;
    let recorded = crate::site_permissions::get(&space, permission, site);
    if auto || recorded.is_some() {
        if recorded == Some(true) {
            crate::site_permissions::touch(&space, site);
        }
        done(auto || recorded == Some(true));
        return;
    }
    ask_approval(id, tool, site, None, done);
}

/// チャットに確認のカードを出して、答えを待つ
fn ask_approval(
    id: SessionId,
    tool: &str,
    site: &str,
    reason: Option<String>,
    done: ApprovalReply,
) {
    let change = with_session(id, |s| {
        s.next_approval += 1;
        let approval = format!("a{}", s.next_approval);
        s.approvals.push((approval.clone(), done));
        s.transcript.push(Item::Approval {
            id: approval,
            tool: tool.to_owned(),
            site: site.to_owned(),
            reason,
            state: Approval::Pending,
        })
    });
    if let Some(change) = change {
        notify(Update::Changed(id, change));
    }
    crate::chat::reveal(id);
}

/// チャットで確認に答えた（許可したら、スペースにサイトの許可として記録する）
pub(crate) fn resolve_approval(id: SessionId, approval: &str, allow: bool) {
    let found = with_session(id, |s| {
        let index = s.approvals.iter().position(|(a, _)| a == approval)?;
        let (_, done) = s.approvals.remove(index);
        // この 1 回だけを尋ねたもの（理由付き）は、サイトの許可として記録しない
        let site = s.transcript.items().iter().find_map(|item| match item {
            Item::Approval {
                id,
                site,
                reason: None,
                ..
            } if id == approval && !site.is_empty() => Some(site.clone()),
            _ => None,
        });
        Some((done, site, s.space().to_owned()))
    })
    .flatten();
    let Some((done, site, space)) = found else {
        return;
    };
    set_approval_state(
        id,
        approval,
        if allow {
            Approval::Allowed
        } else {
            Approval::Denied
        },
    );
    if allow && let Some(site) = site {
        let permission = crate::site_permissions::Permission::AgentActions;
        crate::site_permissions::set(&space, permission, &site, true);
        crate::site_permissions::touch(&space, &site);
    }
    save(id);
    done(allow);
}

fn set_approval_state(id: SessionId, approval: &str, state: Approval) {
    let change = with_session(id, |s| s.transcript.set_approval(approval, state)).flatten();
    if let Some(change) = change {
        notify(Update::Changed(id, change));
    }
}

/// エージェントを止める（次の発言で、保存した会話の続きから起動し直す）
fn stop_agent(session: &mut Session) {
    if let Some(mut running) = session.agent.take() {
        running.kill();
    }
}

/// 選んでいるモデルと思考の深さ
pub(crate) fn model_settings(id: SessionId) -> ModelSettings {
    with_session(id, |s| s.settings.clone()).unwrap_or_default()
}

/// モデルと思考の深さを変える。agy は動いたまま切り替え、Claude Code は起動し直す
/// （返答の途中なら、終わってから）
pub(crate) fn set_model_settings(id: SessionId, settings: ModelSettings) {
    with_session(id, |s| {
        s.settings = settings.clone();
        let busy = s.busy;
        let Some(running) = &mut s.agent else { return };
        if !process::set_settings(running, settings) {
            if busy {
                s.restart_after_turn = true;
            } else {
                stop_agent(s);
            }
        }
    });
    save(id);
    notify(Update::List);
}

/// 確認せずに操作してよいか
pub(crate) fn auto_approve(id: SessionId) -> bool {
    with_session(id, |s| s.auto_approve).unwrap_or(false)
}

/// 確認せずに操作してよいかを切り替える
pub(crate) fn set_auto_approve(id: SessionId, auto: bool) {
    with_session(id, |s| s.auto_approve = auto);
    save(id);
}

/// ツールの呼び出しが終わった。外部のエージェントには返答の区切りがないので、
/// 呼び出しごとに操作中のタブを外す（ユーザーがタブを触っても、止める相手がいないため）
/// 外部のエージェントの呼び出しは、エージェントからの知らせがないので、ここで履歴に残す
fn finish_call(id: SessionId, tool: &str, failed: bool) {
    let result = with_session(id, |s| {
        if s.kind != AgentKind::External {
            return None;
        }
        s.next_approval += 1;
        let change = s.transcript.push(Item::Tool {
            id: format!("x{}", s.next_approval),
            tool: tool.to_owned(),
            status: if failed {
                ToolStatus::Failed
            } else {
                ToolStatus::Done
            },
        });
        Some((std::mem::take(&mut s.locked_tabs), change))
    })
    .flatten();
    let Some((tabs, change)) = result else {
        return;
    };
    for key in tabs {
        exec::set_operating(key, false);
    }
    notify(Update::Changed(id, change));
    save(id);
}

/// 中継との接続が切れた。外部のエージェントなら、答えを待っている確認を許可しなかったことにする
fn disconnected(id: SessionId) {
    if with_session(id, |s| s.kind == AgentKind::External).unwrap_or(false) {
        devtools::release(id);
        finish_turn(id);
        save(id);
    }
}

/// 中継（noctis-agent）のパス（見つからなければ None）
pub(crate) fn bridge_path() -> Option<String> {
    process::bridge_path()
}

/// 外部のエージェントに登録する設定（Claude Code のコマンドと、ほかの MCP クライアントの JSON）
pub(crate) fn external_setup(id: SessionId) -> Option<(String, String)> {
    let token = with_session(id, |s| {
        (s.kind == AgentKind::External).then(|| s.endpoint.token.clone())
    })
    .flatten()?;
    let bridge = process::bridge_path()?;
    let command = format!(
        "claude mcp add noctis -e NOCTIS_AGENT_TOKEN={token} -- {}",
        shell_quote(&bridge)
    );
    let config = serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "noctis": {
                "command": bridge,
                "env": { "NOCTIS_AGENT_TOKEN": token },
            }
        }
    }))
    .ok()?;
    Some((command, config))
}

/// スペースのターミナルのシェルに渡す環境変数。中で動かしたエージェント（Claude Code など）が、
/// 作業フォルダの `.mcp.json` からこれを読んで noctis につなぎ、そのスペースのタブを操作できるようにする。
/// 鍵はファイルに書かず、ここで渡すだけにする。つなぐ先はスペースに 1 つの外部のエージェントのセッション
/// （チャットの会話の一覧に出て、操作の確認もそこで行う。なければ作る）
pub(crate) fn space_terminal_environment(space: &str) -> Option<Vec<(String, String)>> {
    let existing = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .find(|s| s.terminal && s.space() == space)
            .map(|s| s.id)
    });
    let id = match existing {
        Some(id) => id,
        None => create_session_for(space, AgentKind::External, true)?,
    };
    let (socket, token) = with_session(id, |s| {
        (
            s.endpoint.socket.display().to_string(),
            s.endpoint.token.clone(),
        )
    })?;
    Some(vec![
        ("NOCTIS_AGENT_SOCKET".to_owned(), socket),
        ("NOCTIS_AGENT_TOKEN".to_owned(), token),
        ("NOCTIS_AGENT_BRIDGE".to_owned(), process::bridge_path()?),
    ])
}

/// シェルに渡せるよう、単一引用符で囲む
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// ツールを呼んだ記録をセッションのフォルダに足す（`tools.jsonl`）
fn record_tool_call(id: SessionId, tool: &str, arguments: &Value, error: Option<&String>) {
    with_session(id, |session| {
        let line = json!({
            "time": crate::library::now(),
            "tool": tool,
            "arguments": arguments,
            "error": error,
        });
        process::append_tool_log(&session.key, &line.to_string());
    });
}

/// 会話を消して最初からにする（/clear）。セッション（スペースとエージェント）は残す
pub(crate) fn clear_session(id: SessionId) {
    finish_turn(id);
    let old = with_session(id, |session| {
        if let Some(running) = &mut session.agent {
            running.kill();
        }
        session.agent = None;
        session.busy = false;
        session.transcript = Transcript::default();
        (
            session.key.clone(),
            session.kind,
            session.conversation.take(),
        )
    });
    let Some((key, kind, conversation)) = old else {
        return;
    };
    process::remove_data(&key, kind, conversation.as_deref());
    save(id);
    notify(Update::Reset(id));
    notify(Update::State(id));
    notify(Update::List);
}

/// セッションを削除する（会話の記録も消す）
pub(crate) fn delete_session(id: SessionId) {
    close_session(id, true);
    notify(Update::List);
}

/// セッションを閉じる（エージェントを止め、トークンを無効にし、中継との接続を切る）。
/// `forget` なら会話の記録も消す
fn close_session(id: SessionId, forget: bool) {
    finish_turn(id);
    devtools::release(id);
    let removed = SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let index = sessions.iter().position(|s| s.id == id)?;
        Some(sessions.remove(index))
    });
    let Some(mut session) = removed else { return };
    if let Some(running) = &mut session.agent {
        running.kill();
    }
    server::revoke(&session.endpoint.token, session.id);
    if forget || crate::profile::is_temporary() {
        process::remove_data(&session.key, session.kind, session.conversation.as_deref());
    }
}

/// スペースを消したとき、そのスペースのセッションをすべて消す
pub(crate) fn space_removed(space: &str) {
    let ids: Vec<SessionId> = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .filter(|s| s.space() == space)
            .map(|s| s.id)
            .collect()
    });
    for id in ids {
        close_session(id, true);
    }
    clients::space_removed(space);
    notify(Update::List);
}

/// 終了するとき、エージェントを止めてソケットのファイルを消す
pub(crate) fn shutdown() {
    let ids: Vec<SessionId> =
        SESSIONS.with(|sessions| sessions.borrow().iter().map(|s| s.id).collect());
    for id in ids {
        close_session(id, false);
    }
    server::remove_socket();
}

/// 開いているセッションで `f` を実行する（閉じていれば None）
fn with_session<R>(id: SessionId, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSIONS.with(|sessions| sessions.borrow_mut().iter_mut().find(|s| s.id == id).map(f))
}

/// 乱数
fn random_bytes<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .ok()?;
    Some(bytes)
}

/// 推測できないトークン（32 バイトの乱数を 16 進にしたもの）
fn random_token() -> Option<String> {
    let bytes: [u8; 32] = random_bytes()?;
    Some(
        bytes
            .iter()
            .fold(String::with_capacity(64), |mut token, b| {
                use std::fmt::Write as _;
                let _ = write!(token, "{b:02x}");
                token
            }),
    )
}

/// どのスレッドからでも、メインスレッドで `work` を一度だけ動かす
pub(crate) fn on_main(work: impl FnOnce() + Send + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            work();
        }
    });
    // SAFETY: メインキューはブロックをメインスレッドで一度だけ動かす。中身は Send に限っている
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// 動作確認用（チャットの画面ができるまでの間）。
///
/// - `NOCTIS_AGENT_DEBUG=<スペース>,…`: セッションを作り、中継の接続先を標準エラーに出す
/// - `NOCTIS_AGENT_DEBUG_PROMPT=<claude|agy>:<スペース>:<発言>`: エージェントを起動して発言を送る
/// - `NOCTIS_AGENT_DEBUG_AUTO_APPROVE`: 上の 2 つで作るセッションを、ページの操作を確認しないものにする
/// - `NOCTIS_AGENT_DEBUG_MODEL=<モデル>:<思考の深さ>`: 上の発言のセッションのモデルを選ぶ
/// - `NOCTIS_AGENT_DEBUG_SHOW_CHAT`: 起動したら手前のウィンドウでチャットを開く
/// - `NOCTIS_AGENT_DEBUG_EXTERNAL=<スペース>`: 外部のエージェントのセッションを作り、トークンを標準エラーに出す
pub(crate) fn start_debug_session() {
    if let Ok(space) = std::env::var("NOCTIS_AGENT_DEBUG_EXTERNAL")
        && let Some(id) = create_session(space.trim(), AgentKind::External)
    {
        with_session(id, |s| {
            eprintln!(
                "noctis: agent debug external NOCTIS_AGENT_TOKEN={}",
                s.endpoint.token
            );
        });
    }
    if let Ok(spaces) = std::env::var("NOCTIS_AGENT_DEBUG") {
        for space in spaces.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            if let Some(id) = create_session(space, AgentKind::ClaudeCode) {
                if std::env::var_os("NOCTIS_AGENT_DEBUG_AUTO_APPROVE").is_some() {
                    set_auto_approve(id, true);
                }
                with_session(id, |s| {
                    eprintln!(
                        "noctis: agent debug session space={space} NOCTIS_AGENT_SOCKET={} NOCTIS_AGENT_TOKEN={}",
                        s.endpoint.socket.display(),
                        s.endpoint.token
                    );
                });
            }
        }
    }
    if let Ok(spec) = std::env::var("NOCTIS_AGENT_DEBUG_PROMPT") {
        let mut parts = spec.splitn(3, ':');
        let (Some(kind), Some(space), Some(text)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let Some(kind) = AgentKind::from_key(kind) else {
            return;
        };
        if let Some(id) = create_session(space, kind) {
            if std::env::var_os("NOCTIS_AGENT_DEBUG_AUTO_APPROVE").is_some() {
                set_auto_approve(id, true);
            }
            if let Ok(spec) = std::env::var("NOCTIS_AGENT_DEBUG_MODEL") {
                let (model, effort) = spec.split_once(':').unwrap_or((spec.as_str(), ""));
                let some = |v: &str| (!v.is_empty()).then(|| v.to_owned());
                set_model_settings(
                    id,
                    ModelSettings {
                        model: some(model),
                        effort: some(effort),
                        delegate: std::env::var_os("NOCTIS_AGENT_DEBUG_DELEGATE").is_some(),
                    },
                );
            }
            send_prompt(id, text, &[]);
        }
    }
}
