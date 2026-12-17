// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Web 拡張機能（WebKit の WKWebExtension）。
//!
//! 入れた拡張の一覧を `~/Library/Application Support/noctis/Extensions/extensions.json` に保存し、
//! 拡張のファイル（ZIP かフォルダ）も同じ場所に置く（Safari 拡張はアプリの中のものをそのまま読む）。
//!
//! 拡張の設定や保存データはスペースごとに分ける。そのため、スペースごとに
//! WKWebExtensionController を 1 つ作り、そのスペースの Web ビューの設定に付ける。
//! プライベートウィンドウは、別の 1 つ（保存しない）を共有し、許可した拡張だけを読み込む。
//!
//! WebKit の呼び出しの中から、タブやウィンドウを尋ねるデリゲート（`window::extension_bridge`）が
//! 呼ばれることがあるので、状態（STATE）を借りたまま WebKit を呼ばない。

pub(crate) mod install;
pub(crate) mod purge;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly, Message};
use objc2_foundation::{NSArray, NSBundle, NSError, NSString, NSURL, NSUUID};
use objc2_web_kit::{
    WKWebExtension, WKWebExtensionContext, WKWebExtensionContextPermissionStatus,
    WKWebExtensionController, WKWebExtensionControllerConfiguration, WKWebExtensionDataRecord,
    WKWebViewConfiguration, WKWebsiteDataStore,
};
use serde_json::{Value, json};

/// プライベートウィンドウのコントローラのキー（スペースの ID と重ならない）
pub(crate) const PRIVATE_KEY: &str = "private";

/// 一覧を保存するファイルの名前
const REGISTRY_FILE: &str = "extensions.json";

/// 拡張のページの URL のスキーム。拡張ごとに `webkit-extension://<拡張の ID>/` にする
const EXTENSION_SCHEME: &str = "webkit-extension";

/// Personal スペースの拡張のページが使うデータストアの ID（固定。変えると拡張のページのデータが引き継がれない）。
/// Personal のデータストアは既定のデータストアで、そこでは ITP が background の登録を消して止めるため分ける
const PERSONAL_PAGES_STORE_ID: &str = "6E6F6374-6973-4578-9065-6E73696F6E73";

/// 拡張の入手元
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// Chrome ウェブストア（ストアの拡張の ID）
    Store(String),
    /// ファイルから入れたもの（.crx・ZIP・フォルダ）
    File,
    /// インストール済みのアプリに入っている Safari 拡張（`path` はアプリの中の .appex）
    Safari,
}

/// 入れた拡張
#[derive(Clone, Debug)]
pub(crate) struct Installed {
    /// noctis の中での ID（拡張のデータの置き場所の名前にもなるので、変えない）
    pub(crate) id: String,
    pub(crate) source: Source,
    /// 拡張のファイル（ZIP・フォルダ・.appex）
    pub(crate) path: PathBuf,
    /// 入れたときの版（更新を確かめるのに使う）
    pub(crate) version: String,
    /// 無効にしたスペースの ID（新しく作ったスペースでは有効にするため、無効の方を覚える）
    pub(crate) disabled_spaces: Vec<String>,
    /// プライベートウィンドウで動かすか
    pub(crate) private: bool,
    /// ツールバーにボタンを出すか（出さないものはパズルのボタンのメニューから使う）
    pub(crate) pinned: bool,
    /// 最後に更新を確かめた時刻（UNIX 時間の秒）
    pub(crate) checked_at: u64,
}

impl Installed {
    /// `key`（スペースの ID か PRIVATE_KEY）で有効か
    pub(crate) fn is_enabled(&self, key: &str) -> bool {
        if key == PRIVATE_KEY {
            self.private
        } else {
            !self.disabled_spaces.iter().any(|s| s == key)
        }
    }

    fn to_json(&self) -> Value {
        let (source, store_id) = match &self.source {
            Source::Store(id) => ("store", Some(id.clone())),
            Source::File => ("file", None),
            Source::Safari => ("safari", None),
        };
        json!({
            "id": self.id,
            "source": source,
            "storeId": store_id,
            "path": self.path.to_string_lossy(),
            "version": self.version,
            "disabledSpaces": self.disabled_spaces,
            "private": self.private,
            "pinned": self.pinned,
            "checkedAt": self.checked_at,
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let source = match text("source")?.as_str() {
            "store" => Source::Store(text("storeId")?),
            "file" => Source::File,
            "safari" => Source::Safari,
            _ => return None,
        };
        Some(Self {
            id: text("id")?,
            source,
            path: PathBuf::from(text("path")?),
            version: text("version").unwrap_or_default(),
            disabled_spaces: value
                .get("disabledSpaces")
                .and_then(Value::as_array)
                .map_or_default(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                }),
            private: value
                .get("private")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            pinned: value
                .get("pinned")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            checked_at: value.get("checkedAt").and_then(Value::as_u64).unwrap_or(0),
        })
    }
}

#[derive(Default)]
struct State {
    installed: Vec<Installed>,
    /// 読み込めた拡張（ID ごと）
    loaded: HashMap<String, Retained<WKWebExtension>>,
    /// 読み込めなかった拡張のエラー（設定に出す）
    failed: HashMap<String, String>,
    /// スペースごと（とプライベート）のコントローラ
    controllers: HashMap<String, Retained<WKWebExtensionController>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// 一時プロファイルの拡張の置き場所（一時フォルダの中の名前。起動するたびに空にする）
const TEMPORARY_DIRECTORY: &str = "noctis-extensions-temporary";

/// 拡張のファイルの置き場所。一時プロファイルでは、利用者のデータに触れないよう一時フォルダにする
pub(crate) fn directory() -> Option<PathBuf> {
    if crate::profile::is_temporary() {
        return Some(std::env::temp_dir().join(TEMPORARY_DIRECTORY));
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/noctis/Extensions"))
}

/// 起動時に一覧を読み、拡張を読み込み始める（読み込めたものから各スペースで有効にする）
pub(crate) fn init(mtm: MainThreadMarker) {
    // 一時プロファイルは前回入れた拡張を持ち越さない
    if crate::profile::is_temporary()
        && let Some(directory) = directory()
    {
        let _ = std::fs::remove_dir_all(directory);
    }
    let installed = read_registry();
    STATE.with(|state| state.borrow_mut().installed.clone_from(&installed));
    for entry in &installed {
        load_extension(mtm, entry);
    }
    install::check_updates_later(mtm);
}

fn read_registry() -> Vec<Installed> {
    if crate::profile::is_temporary() {
        return Vec::new();
    }
    let Some(path) = directory().map(|d| d.join(REGISTRY_FILE)) else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| v.get("extensions").and_then(Value::as_array).cloned())
        .map_or_default(|list| list.iter().filter_map(Installed::from_json).collect())
}

fn save_registry() {
    if crate::profile::is_temporary() {
        return;
    }
    let Some(directory) = directory() else {
        return;
    };
    let list: Vec<Value> = STATE.with(|s| {
        s.borrow()
            .installed
            .iter()
            .map(Installed::to_json)
            .collect()
    });
    let text = json!({ "extensions": list }).to_string();
    if let Err(error) = std::fs::create_dir_all(&directory)
        .and_then(|()| std::fs::write(directory.join(REGISTRY_FILE), text))
    {
        eprintln!("noctis: 拡張機能の一覧を保存できませんでした: {error}");
    }
}

/// エラーの文言。WebKit が返すエラー（WKNSError）は、objc2 のデバッグビルドの確認で
/// localizedDescription が見つからないと判定されて止まるので、NSObject の description を使う
pub(crate) fn error_text(error: &NSError) -> String {
    // SAFETY: description は NSObject のメソッドで、NSString を返す
    let text: Retained<NSString> = unsafe { objc2::msg_send![error, description] };
    text.to_string()
}

/// 入れた拡張の一覧
pub(crate) fn installed() -> Vec<Installed> {
    STATE.with(|s| s.borrow().installed.clone())
}

/// 読み込めた拡張
pub(crate) fn extension(id: &str) -> Option<Retained<WKWebExtension>> {
    STATE.with(|s| s.borrow().loaded.get(id).cloned())
}

/// 読み込めなかったときのエラー
pub(crate) fn failure(id: &str) -> Option<String> {
    STATE.with(|s| s.borrow().failed.get(id).cloned())
}

/// 拡張のファイルを読み込む（読み込めたら、有効にしているスペースのコントローラに入れる）
fn load_extension(mtm: MainThreadMarker, entry: &Installed) {
    let id = entry.id.clone();
    open_extension(
        mtm,
        &entry.source,
        &entry.path,
        move |result| match result {
            Ok(extension) => {
                STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    state.failed.remove(&id);
                    state.loaded.insert(id.clone(), extension);
                });
                for (key, controller) in installed_controllers() {
                    load_context_if_enabled(&controller, &id, &key);
                }
                crate::window::extensions_changed();
            }
            Err(message) => {
                eprintln!("noctis: 拡張機能 {id} を読み込めませんでした: {message}");
                STATE.with(|s| s.borrow_mut().failed.insert(id.clone(), message));
                crate::window::extensions_changed();
            }
        },
    );
}

/// ファイルから WKWebExtension を作る（入れる前の確認にも使う）。`done` はメインスレッドで呼ばれる
pub(crate) fn open_extension(
    mtm: MainThreadMarker,
    source: &Source,
    path: &Path,
    done: impl Fn(Result<Retained<WKWebExtension>, String>) + 'static,
) {
    let handler = RcBlock::new(move |extension: *mut WKWebExtension, error: *mut NSError| {
        // SAFETY: WebKit が渡す、nil か有効なオブジェクト
        let (extension, error) = unsafe { (extension.as_ref(), error.as_ref()) };
        match extension {
            Some(extension) => done(Ok(extension.retain_ref())),
            None => done(Err(
                error.map_or_else(|| "不明なエラー".to_owned(), error_text)
            )),
        }
    });
    let path_text = NSString::from_str(&path.to_string_lossy());
    // SAFETY: 完了ハンドラは WebKit がメインスレッドで呼ぶ（WKWebExtension はメインスレッド専用）
    unsafe {
        if *source == Source::Safari {
            let Some(bundle) = NSBundle::bundleWithPath(&path_text) else {
                handler.call((std::ptr::null_mut(), std::ptr::null_mut()));
                return;
            };
            WKWebExtension::extensionWithAppExtensionBundle_completionHandler(
                &bundle, &handler, mtm,
            );
        } else {
            let url = NSURL::fileURLWithPath(&path_text);
            WKWebExtension::extensionWithResourceBaseURL_completionHandler(&url, &handler, mtm);
        }
    }
}

/// `Retained` を作り直す小さな拡張（参照から強参照を得る）
trait RetainRef {
    fn retain_ref(&self) -> Retained<Self>;
}

impl<T: objc2::Message> RetainRef for T {
    fn retain_ref(&self) -> Retained<Self> {
        self.retain()
    }
}

/// 作ってあるコントローラ（キーと組で）
pub(crate) fn installed_controllers() -> Vec<(String, Retained<WKWebExtensionController>)> {
    STATE.with(|s| {
        s.borrow()
            .controllers
            .iter()
            .map(|(k, c)| (k.clone(), c.clone()))
            .collect()
    })
}

/// `key` のコントローラ（まだ作っていなければ None）
pub(crate) fn controller(key: &str) -> Option<Retained<WKWebExtensionController>> {
    STATE.with(|s| s.borrow().controllers.get(key).cloned())
}

/// コントローラのキー（スペースの ID か PRIVATE_KEY）
pub(crate) fn key_of_controller(controller: &WKWebExtensionController) -> Option<String> {
    STATE.with(|s| {
        s.borrow()
            .controllers
            .iter()
            .find(|(_, c)| std::ptr::eq(&raw const ***c, controller))
            .map(|(k, _)| k.clone())
    })
}

/// 拡張の中での、noctis の ID（コンテキストの uniqueIdentifier に入れてある）
pub(crate) fn id_of_context(context: &WKWebExtensionContext) -> String {
    // SAFETY: 読み込むときに入れた文字列を読むだけ
    unsafe { context.uniqueIdentifier() }.to_string()
}

/// `key` で有効にしている拡張のコンテキスト（入れた順）
pub(crate) fn contexts(key: &str) -> Vec<(Installed, Retained<WKWebExtensionContext>)> {
    let Some(controller) = controller(key) else {
        return Vec::new();
    };
    installed()
        .into_iter()
        .filter_map(|entry| {
            let extension = extension(&entry.id)?;
            // SAFETY: 読み込んだ拡張のコンテキストを引くだけ
            let context = unsafe { controller.extensionContextForExtension(&extension) }?;
            Some((entry, context))
        })
        .collect()
}

/// Web ビューの設定に、`key` のコントローラを付ける（なければ作る）。
/// `store` はスペースのデータストア。拡張の API が扱うタブの Cookie などと、拡張のページ
/// （background・ポップアップ・設定のページ）の両方をこのデータストアで扱う
pub(crate) fn attach(
    mtm: MainThreadMarker,
    configuration: &WKWebViewConfiguration,
    key: &str,
    store: &WKWebsiteDataStore,
) {
    let controller = controller(key).unwrap_or_else(|| make_controller(mtm, key, store));
    // SAFETY: メインスレッドで作ったばかりの設定に、コントローラを付けるだけ
    unsafe { configuration.setWebExtensionController(Some(&controller)) };
}

/// 拡張のページ（background・ポップアップ・設定のページ）が使うデータストア。
/// Personal は専用のデータストア、ほかはスペースのデータストアと同じ
fn pages_store(
    mtm: MainThreadMarker,
    key: &str,
    store: &WKWebsiteDataStore,
) -> Retained<WKWebsiteDataStore> {
    if key == crate::space::PERSONAL_ID
        && let Some(pages) = personal_pages_store(mtm)
    {
        return pages;
    }
    store.retain()
}

/// Personal スペースの拡張のページ専用のデータストア（一時プロファイルでは使わないので `None`）。
/// スペースのデータストアとは別なので、閲覧データを消すときはこれも消す
pub(crate) fn personal_pages_store(mtm: MainThreadMarker) -> Option<Retained<WKWebsiteDataStore>> {
    if crate::profile::is_temporary() {
        return None;
    }
    let id = NSUUID::initWithUUIDString(
        <NSUUID as objc2::AnyThread>::alloc(),
        &NSString::from_str(PERSONAL_PAGES_STORE_ID),
    )?;
    // SAFETY: メインスレッドで、ID を指定してデータストアを引くだけ
    Some(unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&id, mtm) })
}

/// `key` のコントローラの設定。コントローラの保存データ（chrome.storage など）の置き場所はこれで決まる
fn controller_configuration(
    mtm: MainThreadMarker,
    key: &str,
) -> Retained<WKWebExtensionControllerConfiguration> {
    // SAFETY: メインスレッドで設定を作るだけ
    unsafe {
        if crate::profile::is_temporary() || key == PRIVATE_KEY {
            WKWebExtensionControllerConfiguration::nonPersistentConfiguration(mtm)
        } else {
            match crate::webkit::space_store_id(key) {
                Some(id) => {
                    WKWebExtensionControllerConfiguration::configurationWithIdentifier(&id, mtm)
                }
                None => WKWebExtensionControllerConfiguration::defaultConfiguration(mtm),
            }
        }
    }
}

fn make_controller(
    mtm: MainThreadMarker,
    key: &str,
    store: &WKWebsiteDataStore,
) -> Retained<WKWebExtensionController> {
    // SAFETY: メインスレッドで設定とコントローラを作り、デリゲートを付けるだけ。
    // デリゲートはアプリが終わるまで持っている（thread_local）
    let controller = unsafe {
        let configuration = controller_configuration(mtm, key);
        configuration.setDefaultWebsiteDataStore(Some(store));
        // 拡張のページは、指定しないと既定のデータストア（Personal スペースのもの）で動く。
        // そこではほかのスペースや一時プロファイル・プライベートウィンドウのデータが混ざり、
        // ITP が background の登録を消して止める（Dark Reader のポップアップが進まない）
        let page_configuration = configuration.webViewConfiguration();
        page_configuration.setWebsiteDataStore(&pages_store(mtm, key, store));
        configuration.setWebViewConfiguration(Some(&page_configuration));
        let controller = WKWebExtensionController::initWithConfiguration(
            WKWebExtensionController::alloc(mtm),
            &configuration,
        );
        controller.setDelegate(Some(ProtocolObject::from_ref(
            &*crate::window::extension_bridge::delegate(mtm),
        )));
        controller
    };
    STATE.with(|s| {
        s.borrow_mut()
            .controllers
            .insert(key.to_owned(), controller.clone());
    });
    for entry in installed() {
        load_context_if_enabled(&controller, &entry.id, key);
    }
    controller
}

/// 拡張を `key` で有効にしていて、読み込めていれば、コントローラに入れる
fn load_context_if_enabled(controller: &WKWebExtensionController, id: &str, key: &str) {
    let enabled = installed()
        .iter()
        .any(|entry| entry.id == id && entry.is_enabled(key));
    let Some(extension) = extension(id) else {
        return;
    };
    // SAFETY: メインスレッドでコンテキストを作って読み込むだけ
    unsafe {
        if !enabled
            || controller
                .extensionContextForExtension(&extension)
                .is_some()
        {
            return;
        }
        let context = WKWebExtensionContext::contextForExtension(&extension);
        context.setUniqueIdentifier(&NSString::from_str(id));
        // 指定しないと起動のたびにランダムな URL になり、拡張のページが保存したデータ
        // （ローカルストレージなど）を次に起動したときに読めない
        if let Some(base) =
            NSURL::URLWithString(&NSString::from_str(&format!("{EXTENSION_SCHEME}://{id}/")))
        {
            context.setBaseURL(&base);
        }
        context.setInspectable(true);
        context.setInspectionName(extension.displayName().as_deref());
        // 入れるときに一覧を見せて同意を得ているので、求めている権限とサイトはすべて許可する
        for permission in &extension.requestedPermissions() {
            context.setPermissionStatus_forPermission(
                WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                &permission,
            );
        }
        for pattern in &extension.requestedPermissionMatchPatterns() {
            context.setPermissionStatus_forMatchPattern(
                WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                &pattern,
            );
        }
        // WebKit は保存しないデータストアのページをプライベートとみなす。一時プロファイルは
        // すべて保存しないデータストアなので、許可しないと content script がどのページにも入らない
        context.setHasAccessToPrivateData(key == PRIVATE_KEY || crate::profile::is_temporary());
        if let Err(error) = controller.loadExtensionContext_error(&context) {
            eprintln!(
                "noctis: 拡張機能 {id} を有効にできませんでした: {}",
                error_text(&error)
            );
        }
    }
}

/// 拡張を `key` のコントローラから外す
fn unload_context(controller: &WKWebExtensionController, id: &str) {
    let Some(extension) = extension(id) else {
        return;
    };
    // SAFETY: メインスレッドで、読み込んだコンテキストを外すだけ
    unsafe {
        if let Some(context) = controller.extensionContextForExtension(&extension) {
            let _ = controller.unloadExtensionContext_error(&context);
        }
    }
}

/// 拡張の一覧の 1 件を書き換えて保存する
fn update_entry(id: &str, change: impl FnOnce(&mut Installed)) {
    STATE.with(|s| {
        if let Some(entry) = s.borrow_mut().installed.iter_mut().find(|e| e.id == id) {
            change(entry);
        }
    });
    save_registry();
}

/// 拡張を `key`（スペースの ID か PRIVATE_KEY）で有効 / 無効にする
pub(crate) fn set_enabled(id: &str, key: &str, enabled: bool) {
    update_entry(id, |entry| {
        if key == PRIVATE_KEY {
            entry.private = enabled;
        } else {
            entry.disabled_spaces.retain(|s| s != key);
            if !enabled {
                entry.disabled_spaces.push(key.to_owned());
            }
        }
    });
    if let Some(controller) = controller(key) {
        if enabled {
            load_context_if_enabled(&controller, id, key);
        } else {
            unload_context(&controller, id);
        }
    }
    crate::window::extensions_changed();
}

/// ツールバーにボタンを出すか
pub(crate) fn set_pinned(id: &str, pinned: bool) {
    update_entry(id, |entry| entry.pinned = pinned);
    crate::window::extensions_changed();
}

/// 拡張を加える（`extension` は確認のために読み込んだもの）。全スペースで有効にする
pub(crate) fn add(entry: Installed, extension: Retained<WKWebExtension>) {
    let id = entry.id.clone();
    // 入れ直すときは、前の版をすべてのコントローラから外してから差し替える
    for (_, controller) in installed_controllers() {
        unload_context(&controller, &id);
    }
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.installed.retain(|e| e.id != id);
        state.installed.push(entry);
        state.loaded.insert(id.clone(), extension);
        state.failed.remove(&id);
    });
    save_registry();
    for (key, controller) in installed_controllers() {
        load_context_if_enabled(&controller, &id, &key);
    }
    crate::window::extensions_changed();
}

/// 拡張を新しい版に差し替える（ファイルは呼ぶ側が置き換えてある）
pub(crate) fn replace(id: &str, version: &str, extension: Retained<WKWebExtension>) {
    for (_, controller) in installed_controllers() {
        unload_context(&controller, id);
    }
    update_entry(id, |entry| version.clone_into(&mut entry.version));
    STATE.with(|s| s.borrow_mut().loaded.insert(id.to_owned(), extension));
    for (key, controller) in installed_controllers() {
        load_context_if_enabled(&controller, id, &key);
    }
    crate::window::extensions_changed();
}

/// 更新を確かめた時刻を覚える
pub(crate) fn set_checked_at(id: &str, time: u64) {
    update_entry(id, |entry| entry.checked_at = time);
}

/// 拡張を外す（noctis が置いたファイルも消す。Safari 拡張はアプリのものなので消さない）
pub(crate) fn remove(mtm: MainThreadMarker, id: &str) {
    for (_, controller) in installed_controllers() {
        unload_context(&controller, id);
    }
    remove_data(mtm, id);
    let removed = STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.loaded.remove(id);
        state.failed.remove(id);
        let index = state.installed.iter().position(|e| e.id == id)?;
        Some(state.installed.remove(index))
    });
    if let Some(entry) = removed
        && entry.source != Source::Safari
    {
        let _ = if entry.path.is_dir() {
            std::fs::remove_dir_all(&entry.path)
        } else {
            std::fs::remove_file(&entry.path)
        };
    }
    save_registry();
    crate::window::extensions_changed();
}

/// 拡張が保存したデータ（chrome.storage など）を、すべてのスペースのコントローラから消す。
/// 拡張のページのデータ（ローカルストレージなど）は API では消せないので、次に起動したときに
/// `purge::run` が保存ファイルから消す。
/// 消すのは待たない（終わらなくても、次に同じ拡張を入れるときは新しい ID になる）
fn remove_data(mtm: MainThreadMarker, id: &str) {
    // まだ作っていないスペースのコントローラは、消すためだけに作る（保存しないものは除く）
    let mut controllers: Vec<_> = installed_controllers()
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    if !crate::profile::is_temporary() {
        for space in crate::space::all() {
            if controller(&space.id).is_none() {
                // SAFETY: メインスレッドで、設定からコントローラを作るだけ（デリゲートは付けない）
                controllers.push(unsafe {
                    WKWebExtensionController::initWithConfiguration(
                        WKWebExtensionController::alloc(mtm),
                        &controller_configuration(mtm, &space.id),
                    )
                });
            }
        }
    }
    for controller in controllers {
        remove_controller_data(mtm, &controller, id);
    }
}

/// コントローラの保存データのうち、拡張 `id` のものを消す
fn remove_controller_data(mtm: MainThreadMarker, controller: &WKWebExtensionController, id: &str) {
    let id = id.to_owned();
    let target = controller.retain();
    let fetched = RcBlock::new(
        move |records: std::ptr::NonNull<NSArray<WKWebExtensionDataRecord>>| {
            // SAFETY: WebKit がメインスレッドで、記録の配列を渡して呼ぶ
            let records = unsafe { records.as_ref() };
            let matching: Vec<_> = records
                .iter()
                .filter(|record| {
                    // SAFETY: 記録の ID を読むだけ
                    unsafe { record.uniqueIdentifier() }.to_string() == id
                })
                .collect();
            if matching.is_empty() {
                return;
            }
            let done = RcBlock::new(|| {});
            // SAFETY: メインスレッドで、取ってきた記録のデータを消すだけ。コントローラは target が持っている
            unsafe {
                target.removeDataOfTypes_fromDataRecords_completionHandler(
                    &WKWebExtensionController::allExtensionDataTypes(mtm),
                    &NSArray::from_retained_slice(&matching),
                    &done,
                );
            }
        },
    );
    // SAFETY: メインスレッドで、すべての種類の記録を取ってくるだけ
    unsafe {
        controller.fetchDataRecordsOfTypes_completionHandler(
            &WKWebExtensionController::allExtensionDataTypes(mtm),
            &fetched,
        );
    }
}

/// スペースを消したら、そのコントローラを捨てる
pub(crate) fn forget_space(space: &str) {
    STATE.with(|s| s.borrow_mut().controllers.remove(space));
}

/// 新しい拡張の ID
pub(crate) fn new_id() -> String {
    NSUUID::new().UUIDString().to_string().to_lowercase()
}

/// 拡張が求めているのに WebKit が対応していない権限（manifest.json の permissions のうち、
/// 受け付けられなかったもの）
pub(crate) fn unsupported_permissions(extension: &WKWebExtension) -> Vec<String> {
    // SAFETY: 読み込んだ拡張の値を読むだけ
    let (manifest, granted, patterns) = unsafe {
        (
            extension.manifest(),
            extension.requestedPermissions(),
            extension.allRequestedMatchPatterns(),
        )
    };
    let granted: Vec<String> = granted.iter().map(|p| p.to_string()).collect();
    // SAFETY: 読み込んだ拡張の値を読むだけ
    let patterns: Vec<String> = patterns
        .iter()
        .map(|p| unsafe { p.string() }.to_string())
        .collect();
    let mut unsupported = Vec::new();
    for key in ["permissions", "optional_permissions"] {
        let Some(list) = manifest
            .objectForKey(&NSString::from_str(key))
            .and_then(|v| v.downcast::<objc2_foundation::NSArray>().ok())
        else {
            continue;
        };
        for item in &list {
            let Some(name) = item.downcast_ref::<NSString>().map(ToString::to_string) else {
                continue;
            };
            // サイトの指定（<all_urls> や *://*/*）は権限ではない
            let is_pattern = name.contains("://") || name == "<all_urls>";
            if !is_pattern && !granted.contains(&name) && !patterns.contains(&name) {
                // SAFETY: 読み込んだ拡張の値を読むだけ
                let optional = unsafe { extension.optionalPermissions() };
                if !optional.iter().any(|p| p.to_string() == name) {
                    unsupported.push(name);
                }
            }
        }
    }
    unsupported.sort();
    unsupported.dedup();
    unsupported
}
