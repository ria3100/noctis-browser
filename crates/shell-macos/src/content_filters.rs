// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! フィルタ一覧（EasyList など）による広告・トラッカーのブロックと、Cookie の同意バナーの非表示。
//!
//! 一覧は起動したときに配布元から取得し、`UPDATE_INTERVAL` ごとに取得し直す（同梱しない）。
//! 取得した文は保存しておき、`noctis_core::filter_list` で WebKit の規則に変えて、一覧ごとに
//! WKContentRuleList に組み立てる（組み立てたものは WebKit が保存するので、次の起動では組み立てない）。
//! 規則はすべてのスペースで共通。アドレスバーの盾で「ブロックしない」にしたサイトは、
//! どのスペースのものもまとめて、一覧の後ろに例外として入れる（WebKit の例外は同じ一覧の中にしか効かないため）。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, Message};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSOperationQueue, NSString, NSTimer, NSURL, NSURLResponse,
    NSURLSession, NSUserDefaults,
};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};

/// 使うフィルタ一覧（保存の名前・配布元の URL）
const LISTS: [(&str, &str); 4] = [
    ("easylist", "https://easylist.to/easylist/easylist.txt"),
    (
        "easyprivacy",
        "https://easylist.to/easylist/easyprivacy.txt",
    ),
    // Cookie の同意バナー（EasyList Cookie）
    (
        "cookie",
        "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
    ),
    // 日本のサイトの広告（AdGuard Japanese）
    (
        "japanese",
        "https://filters.adtidy.org/extension/ublock/filters/7.txt",
    ),
];

/// 一覧を取得し直す間隔（秒。4 日）
const UPDATE_INTERVAL: i64 = 4 * 24 * 3600;

/// 取得し直す時期かを確かめる間隔（秒。6 時間）
const CHECK_SECONDS: f64 = 6.0 * 3600.0;

/// 規則の作り方の版（変えたら、保存した一覧から組み立て直す）
const CONVERTER_VERSION: u32 = 1;

/// WebKit に保存する規則の名前の頭（後ろに一覧の名前を付ける）
const IDENTIFIER_PREFIX: &str = "noctis-filter.";

/// 一覧を取得した時刻（NSUserDefaults のキーの頭。UNIX 時間の秒）
const DEFAULTS_UPDATED: &str = "ContentFilterUpdated.";

/// 組み立てたときの、規則の版と例外（NSUserDefaults のキーの頭。同じなら組み立て直さない）
const DEFAULTS_STATE: &str = "ContentFilterState.";

thread_local! {
    /// 組み立てた一覧（名前と規則）
    static LOADED: RefCell<Vec<(&'static str, Retained<WKContentRuleList>)>> =
        const { RefCell::new(Vec::new()) };
    /// 取得・組み立ての途中の一覧の数
    static PENDING: Cell<usize> = const { Cell::new(0) };
    /// すべて組み立て終わったら動かすもの（例外を変えたあと、そのサイトのタブを読み込み直す）
    static AFTER_BUILD: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

/// 組み立てた一覧の規則（Web ビューに入れる）
pub(crate) fn rule_lists() -> Vec<Retained<WKContentRuleList>> {
    LOADED.with(|l| l.borrow().iter().map(|(_, list)| list.clone()).collect())
}

/// 読み込み始める（起動したときと、ブロックを入れたとき。2 回目からは何もしない）
pub(crate) fn start() {
    if !crate::content_blocker::enabled() || STARTED.with(|s| s.replace(true)) {
        return;
    }
    for (name, url) in LISTS {
        load(name, url);
    }
    let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
        if !crate::content_blocker::enabled() {
            return;
        }
        for (name, url) in LISTS {
            if is_stale(name) {
                download(name, url);
            }
        }
    });
    // SAFETY: メインスレッドのランループにタイマーを足すだけ。ブロックは 'static の値しか持たない
    let timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(CHECK_SECONDS, true, &block)
    };
    // アプリが終わるまで動かし続ける
    std::mem::forget(timer);
}

/// 「ブロックしない」のサイトが変わった。保存した一覧から組み立て直し、終わったら `then` を動かす
pub(crate) fn exceptions_changed(then: impl FnOnce() + 'static) {
    if !STARTED.with(Cell::get) {
        then();
        return;
    }
    AFTER_BUILD.with(|a| a.borrow_mut().push(Box::new(then)));
    for (name, url) in LISTS {
        match read_saved(name) {
            Some(text) => build(name, text),
            None => download(name, url),
        }
    }
}

/// 一覧を用意する。新しく、組み立てた時と同じ条件なら保存した規則を引き、そうでなければ組み立てる。
/// 古いか、保存した文がなければ取得する
fn load(name: &'static str, url: &'static str) {
    if is_stale(name) {
        download(name, url);
        return;
    }
    let Some(text) = read_saved(name) else {
        download(name, url);
        return;
    };
    if saved_state(name).as_deref() != Some(state(&exceptions()).as_str()) {
        build(name, text);
        return;
    }
    let Some(store) = store() else {
        return;
    };
    begin();
    let done = RcBlock::new(move |list: *mut WKContentRuleList, _error: *mut NSError| {
        // SAFETY: WebKit がメインスレッドで、保存した規則（なければ nil）を渡して呼ぶ
        match unsafe { list.as_ref() } {
            Some(list) => loaded(name, list.retain()),
            None => build(name, text.clone()),
        }
        end();
    });
    // SAFETY: 名前と、型の合った完了ハンドラを渡すだけ
    unsafe {
        store.lookUpContentRuleListForIdentifier_completionHandler(
            Some(&identifier(name)),
            Some(&done),
        );
    }
}

/// 配布元から取得して保存し、組み立てる（取得できなければ、保存した文から組み立てる）
fn download(name: &'static str, url: &'static str) {
    let Some(address) = NSURL::URLWithString(&NSString::from_str(url)) else {
        return;
    };
    begin();
    let handler = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, _error: *mut NSError| {
            // SAFETY: NSURLSession が、受け取ったデータと応答（なければ nil）を渡して呼ぶ（このブロックの間有効）
            let (data, response) = unsafe { (data.as_ref(), response.as_ref()) };
            let ok = response
                .and_then(|r| r.downcast_ref::<NSHTTPURLResponse>())
                .is_some_and(|r| r.statusCode() == 200);
            let text = data
                .filter(|_| ok)
                .map(|d| String::from_utf8_lossy(&d.to_vec()).into_owned())
                // 一覧らしいか（エラーのページなどを保存しない）
                .filter(|t| t.contains("[Adblock") || t.starts_with('!'));
            // NSURLSession のスレッドで呼ばれるので、メインスレッドで続ける
            on_main(move || {
                if let Some(text) = text.clone() {
                    save_text(name, &text);
                    build(name, text);
                } else {
                    eprintln!("noctis: filter list {name}: download failed");
                    if !LOADED.with(|l| l.borrow().iter().any(|(n, _)| *n == name))
                        && let Some(text) = read_saved(name)
                    {
                        build(name, text);
                    }
                }
                end();
            });
        },
    );
    // SAFETY: 完了ハンドラは String（Send）と 'static な値しか持たず、どのスレッドで呼ばれてもよい
    let task = unsafe {
        NSURLSession::sharedSession().dataTaskWithURL_completionHandler(&address, &handler)
    };
    task.resume();
}

/// 一覧の文を WebKit の規則にして組み立てる（変換は別のスレッドで、組み立ては WebKit が裏で行う）
fn build(name: &'static str, text: String) {
    let exceptions = exceptions();
    let current = state(&exceptions);
    begin();
    std::thread::spawn(move || {
        let mut rules = noctis_core::filter_list::convert(&text).into_rules();
        for domain in &exceptions {
            rules.push(serde_json::json!({
                "trigger": { "url-filter": ".*", "if-domain": [format!("*{domain}")] },
                "action": { "type": "ignore-previous-rules" },
            }));
        }
        let json = serde_json::Value::Array(rules).to_string();
        on_main(move || {
            compile(name, &json, &current);
            end();
        });
    });
}

/// WebKit に組み立てさせる
fn compile(name: &'static str, json: &str, current: &str) {
    let Some(store) = store() else {
        return;
    };
    begin();
    let current = current.to_owned();
    let done = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
        // SAFETY: WebKit がメインスレッドで、組み立てた規則（または nil）を渡して呼ぶ
        if let Some(list) = unsafe { list.as_ref() } {
            set_saved_state(name, &current);
            loaded(name, list.retain());
        }
        // SAFETY: 同じく、エラー（または nil）
        if let Some(error) = unsafe { error.as_ref() } {
            eprintln!(
                "noctis: filter list {name}: {}",
                error.localizedDescription()
            );
        }
        end();
    });
    // SAFETY: 名前と JSON の文字列、型の合った完了ハンドラを渡すだけ
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&identifier(name)),
            Some(&NSString::from_str(json)),
            Some(&done),
        );
    }
}

/// 組み立てた（引いた）一覧を入れ替えて、すべてのタブに入れ直す
fn loaded(name: &'static str, list: Retained<WKContentRuleList>) {
    LOADED.with(|l| {
        let mut lists = l.borrow_mut();
        lists.retain(|(n, _)| *n != name);
        lists.push((name, list));
    });
    crate::window::refresh_content_blocking();
}

fn begin() {
    PENDING.with(|p| p.set(p.get() + 1));
}

/// 途中の処理が 1 つ終わった。すべて終わったら、待っていたものを動かす
fn end() {
    let left = PENDING.with(|p| {
        p.set(p.get().saturating_sub(1));
        p.get()
    });
    if left == 0 {
        for then in AFTER_BUILD.with(|a| std::mem::take(&mut *a.borrow_mut())) {
            then();
        }
    }
}

/// メインスレッドで後から動かす（どのスレッドからも呼べる。`work` は別のスレッドへ送れるものに限る）
fn on_main(work: impl Fn() + Send + 'static) {
    let block = RcBlock::new(work);
    // SAFETY: メインキューはブロックをメインスレッドで動かす。ブロックが持つのは Send の値だけ
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// 例外に入れるサイト（すべてのスペースの「ブロックしない」。プライベートウィンドウのものは除く）
fn exceptions() -> Vec<String> {
    let mut domains: Vec<String> = crate::space::all()
        .iter()
        .flat_map(|s| crate::content_blocker::exceptions_of(&s.id))
        .collect();
    domains.sort();
    domains.dedup();
    domains
}

/// 組み立てたときの条件（規則の版と例外）
fn state(exceptions: &[String]) -> String {
    format!("{CONVERTER_VERSION}:{}", exceptions.join(","))
}

fn identifier(name: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{IDENTIFIER_PREFIX}{name}"))
}

/// 一覧の文と組み立てた規則の保存先。一時プロファイルでは一時フォルダ
fn directory() -> Option<PathBuf> {
    if crate::profile::is_temporary() {
        return Some(std::env::temp_dir().join("noctis-filters"));
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/noctis/filters"))
}

/// 組み立てた規則の保存先（一時プロファイルでは一時フォルダ、そうでなければ WebKit の既定の場所）
fn store() -> Option<Retained<WKContentRuleListStore>> {
    let mtm = MainThreadMarker::new()?;
    if crate::profile::is_temporary() {
        let dir = directory()?.join("compiled");
        let _ = std::fs::create_dir_all(&dir);
        let url = NSURL::fileURLWithPath(&NSString::from_str(&dir.to_string_lossy()));
        // SAFETY: メインスレッドで、書き込めるフォルダの URL を渡して保存先を作るだけ
        return unsafe { WKContentRuleListStore::storeWithURL(Some(&url), mtm) };
    }
    // SAFETY: メインスレッドで既定の保存先を引くだけ
    unsafe { WKContentRuleListStore::defaultStore(mtm) }
}

fn read_saved(name: &str) -> Option<String> {
    std::fs::read_to_string(directory()?.join(format!("{name}.txt"))).ok()
}

fn save_text(name: &str, text: &str) {
    let Some(dir) = directory() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    if std::fs::write(dir.join(format!("{name}.txt")), text).is_ok() {
        set_integer(&format!("{DEFAULTS_UPDATED}{name}"), crate::library::now());
    }
}

/// 取得し直す時期か（取得したことがなければ true）
fn is_stale(name: &str) -> bool {
    let updated = NSUserDefaults::standardUserDefaults()
        .integerForKey(&NSString::from_str(&format!("{DEFAULTS_UPDATED}{name}")));
    let updated = i64::try_from(updated).unwrap_or(0);
    crate::library::now() - updated >= UPDATE_INTERVAL || read_saved(name).is_none()
}

fn saved_state(name: &str) -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(&format!("{DEFAULTS_STATE}{name}")))
        .map(|s| s.to_string())
}

fn set_saved_state(name: &str, state: &str) {
    if crate::profile::is_temporary() {
        return;
    }
    // SAFETY: NSString は NSUserDefaults に保存できる値（プロパティリストの型）
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(state)),
            &NSString::from_str(&format!("{DEFAULTS_STATE}{name}")),
        );
    }
}

fn set_integer(key: &str, value: i64) {
    if crate::profile::is_temporary() {
        return;
    }
    NSUserDefaults::standardUserDefaults().setInteger_forKey(
        isize::try_from(value).unwrap_or(0),
        &NSString::from_str(key),
    );
}
