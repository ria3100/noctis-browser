// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! noctis の外のエージェント（設定に noctis を登録したもの）からの接続の承認。
//!
//! 外のエージェントの設定にはトークンを書かない。中継（`noctis-agent`）はトークンの代わりに
//! `CLIENT_HELLO` を送り、noctis はソケットの相手（中継）の親のプロセスを、つないできたプログラムとして調べる。
//! 初めてのプログラムは、利用者が承認し、つなぐスペースを選ぶ。承認したプログラムは、
//! そのスペースの外部のエージェントのセッションにつなぐ（次からは尋ねない。設定の「エージェント」で取り消せる）。
//! プログラムはパスで見分ける。node などのインタープリタは、動かしているスクリプトのパスも含める。

use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;

use noctis_agent::adapter::AgentKind;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSAlert, NSAlertStyle, NSApplication, NSPopUpButton};
use objc2_foundation::{NSRect, NSSize, NSString, NSUserDefaults};
use serde_json::{Value, json};

use super::SessionId;

/// 中継がトークンの代わりに送る最初の行
pub(super) const CLIENT_HELLO: &str = "noctis-agent-client";

/// 承認したプログラム（NSUserDefaults のキー。JSON の配列）
const DEFAULTS_CLIENTS: &str = "AgentClients";

/// スクリプトのパスも見分けに使うインタープリタ
const INTERPRETERS: [&str; 6] = ["node", "bun", "deno", "python", "ruby", "perl"];

/// 間に挟まるだけのプログラム（これらが起動したときは、その親をつないできたプログラムとする）
const LAUNCHERS: [&str; 6] = ["sh", "bash", "zsh", "dash", "env", "npx"];

/// 親をたどる上限
const MAX_ANCESTORS: usize = 4;

/// 承認のシートのスペースの選択欄の幅
const SPACE_POPUP_WIDTH: f64 = 240.0;

/// getsockopt の、Unix ドメインソケットの相手のプロセス ID（sys/un.h の SOL_LOCAL と LOCAL_PEERPID）
const SOL_LOCAL: i32 = 0;
const LOCAL_PEERPID: i32 = 2;

/// proc_pidinfo の PROC_PIDTBSDINFO と、struct proc_bsdinfo の大きさ・pbi_ppid の位置
const PROC_PIDTBSDINFO: i32 = 3;
const PROC_BSDINFO_SIZE: usize = 136;
const PBI_PPID_OFFSET: usize = 16;

/// proc_pidpath のパスの長さの上限（PROC_PIDPATHINFO_MAXSIZE）
const PATH_MAX_SIZE: usize = 4096;

unsafe extern "C" {
    fn getsockopt(socket: i32, level: i32, name: i32, value: *mut c_void, len: *mut u32) -> i32;
    fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut c_void, size: i32) -> i32;
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

/// つないできたプログラム
#[derive(Clone)]
pub(super) struct Client {
    /// 見分けに使う文字列（実行ファイルのパス。インタープリタならスクリプトのパスも）
    key: String,
    /// 利用者に見せる名前
    name: String,
    /// 利用者に見せるパス
    path: String,
}

/// ソケットの相手（中継）のプロセス ID
fn peer_pid(stream: &UnixStream) -> Option<i32> {
    let mut pid: i32 = 0;
    let mut len = u32::try_from(std::mem::size_of::<i32>()).ok()?;
    // SAFETY: 開いているソケットの記述子と、i32 1 つ分の書き込み先とその大きさを渡すだけ
    let result = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            SOL_LOCAL,
            LOCAL_PEERPID,
            (&raw mut pid).cast(),
            &raw mut len,
        )
    };
    (result == 0 && pid > 0).then_some(pid)
}

/// プロセスの親のプロセス ID
fn parent_pid(pid: i32) -> Option<i32> {
    let mut info = [0u8; PROC_BSDINFO_SIZE];
    let size = i32::try_from(PROC_BSDINFO_SIZE).ok()?;
    // SAFETY: struct proc_bsdinfo の大きさの書き込み先と、その大きさを渡すだけ
    let written = unsafe { proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), size) };
    if written != size {
        return None;
    }
    let bytes: [u8; 4] = info[PBI_PPID_OFFSET..PBI_PPID_OFFSET + 4].try_into().ok()?;
    let parent = i32::try_from(u32::from_ne_bytes(bytes)).ok()?;
    (parent > 1).then_some(parent)
}

/// プロセスの実行ファイルのパス
fn executable(pid: i32) -> Option<String> {
    let mut buffer = vec![0u8; PATH_MAX_SIZE];
    let size = u32::try_from(PATH_MAX_SIZE).ok()?;
    // SAFETY: PROC_PIDPATHINFO_MAXSIZE の大きさの書き込み先と、その大きさを渡すだけ
    let written = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast(), size) };
    let written = usize::try_from(written).ok().filter(|n| *n > 0)?;
    buffer.truncate(written);
    String::from_utf8(buffer).ok()
}

/// インタープリタが動かしているスクリプト（引数のうち、- で始まらない最初のもの）
fn script_of(pid: i32) -> Option<String> {
    let output = std::process::Command::new("/bin/ps")
        .args(["-o", "args=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let args = String::from_utf8_lossy(&output.stdout);
    args.split_whitespace()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .map(str::to_owned)
}

/// ソケットの相手から、つないできたプログラムを調べる（接続のスレッドで呼ぶ）
pub(super) fn identify(stream: &UnixStream) -> Option<Client> {
    let mut parent = parent_pid(peer_pid(stream)?)?;
    let mut path = executable(parent)?;
    for _ in 0..MAX_ANCESTORS {
        let file = path.rsplit('/').next().unwrap_or(&path);
        if !LAUNCHERS.contains(&file) {
            break;
        }
        parent = parent_pid(parent)?;
        path = executable(parent)?;
    }
    let file = path.rsplit('/').next().unwrap_or(&path).to_owned();
    // python3.12 のように版の付いた名前も含める
    let interpreter = INTERPRETERS.iter().any(|name| {
        file.strip_prefix(name)
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
    });
    let script = interpreter.then(|| script_of(parent)).flatten();
    let name = if let Some(app) = path.split('/').find_map(|part| part.strip_suffix(".app")) {
        app.to_owned()
    } else if let Some(script) = &script {
        let base = script.rsplit('/').next().unwrap_or(script);
        base.split('.').next().unwrap_or(base).to_owned()
    } else {
        file
    };
    let (key, shown) = match script {
        Some(script) => (
            format!("{}\t{}", without_versions(&path), without_versions(&script)),
            format!("{path} {script}"),
        ),
        None => (without_versions(&path), path),
    };
    Some(Client {
        key,
        name,
        path: shown,
    })
}

/// パスのうち版の番号の部分（数字で始まり . を含むもの）を * にする。更新で版のフォルダが変わっても、
/// 同じプログラムとして扱うため
fn without_versions(path: &str) -> String {
    path.split('/')
        .map(|part| {
            if part.starts_with(|c: char| c.is_ascii_digit()) && part.contains('.') {
                "*"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// 承認したプログラムの記録
#[derive(Clone)]
pub(crate) struct Approved {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) space: String,
    /// つなぐセッション（session_key）
    session: String,
}

thread_local! {
    /// 一時的なプロファイルで承認したプログラム（保存しない）
    static TEMPORARY: std::cell::RefCell<Vec<Approved>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 承認したプログラムの一覧
pub(crate) fn approved() -> Vec<Approved> {
    if crate::profile::is_temporary() {
        return TEMPORARY.with(|t| t.borrow().clone());
    }
    let Some(json) =
        NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str(DEFAULTS_CLIENTS))
    else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str(&json.to_string()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let text = |name: &str| item.get(name)?.as_str().map(str::to_owned);
            Some(Approved {
                key: text("key")?,
                name: text("name")?,
                path: text("path")?,
                space: text("space")?,
                session: text("session")?,
            })
        })
        .collect()
}

fn save(list: Vec<Approved>) {
    if crate::profile::is_temporary() {
        TEMPORARY.with(|t| *t.borrow_mut() = list);
        return;
    }
    let json = Value::Array(
        list.iter()
            .map(|a| {
                json!({ "key": a.key, "name": a.name, "path": a.path, "space": a.space, "session": a.session })
            })
            .collect(),
    );
    // SAFETY: NSString（プロパティリストとして保存できる値）を入れる
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&json.to_string())),
            &NSString::from_str(DEFAULTS_CLIENTS),
        );
    }
}

/// 承認を取り消す（つないでいれば切る。会話は残す）
pub(crate) fn revoke(key: &str) {
    let mut list = approved();
    let Some(index) = list.iter().position(|a| a.key == key) else {
        return;
    };
    let removed = list.remove(index);
    save(list);
    if let Some(id) = super::session_for_key(&removed.session) {
        super::server::disconnect(id);
    }
}

/// スペースを消したとき、そのスペースにつなぐ承認も消す
pub(super) fn space_removed(space: &str) {
    let mut list = approved();
    list.retain(|a| a.space != space);
    save(list);
}

/// つないできたプログラムを承認済みか確かめ、まだなら利用者に尋ねる（メインスレッド）。
/// つなぐセッションを `reply` に送る（断ったら None）
pub(super) fn authorize(client: &Client, reply: &mpsc::Sender<Option<SessionId>>) {
    let mut list = approved();
    if let Some(index) = list.iter().position(|a| a.key == client.key) {
        let record = &mut list[index];
        let session = super::session_for_key(&record.session).or_else(|| {
            // 会話を消していたら、同じスペースに作り直す
            let id = super::create_session(&record.space, AgentKind::External)?;
            record.session = super::session_key(id)?;
            Some(id)
        });
        save(list);
        let _ = reply.send(session);
        return;
    }
    let session = ask(client).and_then(|space| {
        let id = super::create_session(&space, AgentKind::External)?;
        let mut list = approved();
        list.push(Approved {
            key: client.key.clone(),
            name: client.name.clone(),
            path: client.path.clone(),
            space,
            session: super::session_key(id)?,
        });
        save(list);
        Some(id)
    });
    crate::window::agent_client_settings::refresh();
    let _ = reply.send(session);
}

/// 承認を尋ねる。許可したらつなぐスペースの ID
fn ask(client: &Client) -> Option<String> {
    let mtm = MainThreadMarker::new()?;
    let spaces = crate::space::all();
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(&format!(
        "「{}」が noctis に接続しようとしています",
        client.name
    )));
    alert.setInformativeText(&NSString::from_str(&format!(
        "{}\n\n許可すると、選んだスペースのタブを読んだり操作したりできます（操作の確認は、これまでどおりエージェントのカラムに出ます）。",
        client.path
    )));
    let popup = NSPopUpButton::initWithFrame_pullsDown(
        NSPopUpButton::alloc(mtm),
        NSRect::new(
            objc2_foundation::NSPoint::new(0.0, 0.0),
            NSSize::new(SPACE_POPUP_WIDTH, 26.0),
        ),
        false,
    );
    for space in &spaces {
        popup.addItemWithTitle(&NSString::from_str(&space.name));
    }
    alert.setAccessoryView(Some(&popup));
    alert.addButtonWithTitle(&NSString::from_str("許可"));
    alert
        .addButtonWithTitle(&NSString::from_str("許可しない"))
        .setKeyEquivalent(&NSString::from_str("\u{1b}"));
    NSApplication::sharedApplication(mtm).activate();
    // 最初のボタン（許可）は NSAlertFirstButtonReturn（1000）
    if alert.runModal() != 1000 {
        return None;
    }
    let index = usize::try_from(popup.indexOfSelectedItem()).ok()?;
    spaces.get(index).map(|s| s.id.clone())
}
