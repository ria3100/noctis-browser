// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Web 通知（Notification API）を macOS の通知センターに出す。
//!
//! WKWebView には Web 通知を受け取る公開 API がないため、WebKit の C API
//! （WKNotificationManagerSetProvider など。非公開）で通知を受け取り、UNUserNotificationCenter で出す。
//! UNUserNotificationCenter は .app から起動したときしか使えない（scripts/bundle.sh を参照）。
//! サイトごとの許可はスペースごとに site_permissions に保存する。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

use block2::RcBlock;
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::NSApplication;
use objc2_foundation::{
    NSArray, NSBundle, NSDictionary, NSMutableDictionary, NSNumber, NSObject, NSObjectProtocol,
    NSOperationQueue, NSString,
};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use objc2_web_kit::{WKWebView, WKWebsiteDataStore};

use crate::site_permissions::{self, Permission};

/// WebKit の C API の参照（WKTypeRef など）
type Ref = *const c_void;

/// `WKNotificationProviderV0`（WKNotificationProvider.h）
#[repr(C)]
struct ProviderV0 {
    version: i32,
    client_info: *const c_void,
    show: extern "C" fn(Ref, Ref, *const c_void),
    cancel: extern "C" fn(Ref, *const c_void),
    did_destroy_notification: extern "C" fn(Ref, *const c_void),
    add_notification_manager: extern "C" fn(Ref, *const c_void),
    remove_notification_manager: extern "C" fn(Ref, *const c_void),
    notification_permissions: extern "C" fn(*const c_void) -> Ref,
    clear_notifications: extern "C" fn(Ref, *const c_void),
}

/// 使う C API の関数（WebKit.framework から実行時に探す）
struct Api {
    page_get_context: extern "C" fn(Ref) -> Ref,
    context_get_notification_manager: extern "C" fn(Ref) -> Ref,
    manager_set_provider: extern "C" fn(Ref, *const ProviderV0),
    manager_did_show: extern "C" fn(Ref, u64),
    manager_did_click: extern "C" fn(Ref, u64),
    notification_get_id: extern "C" fn(Ref) -> u64,
    notification_copy_title: extern "C" fn(Ref) -> Ref,
    notification_copy_body: extern "C" fn(Ref) -> Ref,
    notification_copy_tag: extern "C" fn(Ref) -> Ref,
    notification_get_security_origin: extern "C" fn(Ref) -> Ref,
    notification_get_alert: extern "C" fn(Ref) -> u32,
    security_origin_copy_to_string: extern "C" fn(Ref) -> Ref,
    string_copy_cf_string: extern "C" fn(Ref, Ref) -> *mut NSString,
    dictionary_create: extern "C" fn(*const Ref, *const Ref, usize) -> Ref,
    release: extern "C" fn(Ref),
}

/// `WKNotificationAlert` のうち、音を鳴らさない通知
const ALERT_SILENT: u32 = 1;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// dlsym の RTLD_DEFAULT（読み込み済みの全ライブラリから探す）
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

// 関数の型は Api の各フィールドの宣言から決まる
#[expect(
    clippy::missing_transmute_annotations,
    reason = "関数の型は Api の各フィールドの宣言から決まる"
)]
fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        macro_rules! sym {
            ($name:literal) => {{
                let name = CStr::from_bytes_with_nul(concat!($name, "\0").as_bytes()).ok()?;
                // SAFETY: name は NUL 終端の C 文字列。RTLD_DEFAULT で読み込み済みの WebKit から探すだけ
                let f = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
                if f.is_null() {
                    return None;
                }
                // SAFETY: WebKit の C API の宣言（WK*.h）と同じ型にしている
                unsafe { std::mem::transmute::<*mut c_void, _>(f) }
            }};
        }
        Some(Api {
            page_get_context: sym!("WKPageGetContext"),
            context_get_notification_manager: sym!("WKContextGetNotificationManager"),
            manager_set_provider: sym!("WKNotificationManagerSetProvider"),
            manager_did_show: sym!("WKNotificationManagerProviderDidShowNotification"),
            manager_did_click: sym!("WKNotificationManagerProviderDidClickNotification"),
            notification_get_id: sym!("WKNotificationGetID"),
            notification_copy_title: sym!("WKNotificationCopyTitle"),
            notification_copy_body: sym!("WKNotificationCopyBody"),
            notification_copy_tag: sym!("WKNotificationCopyTag"),
            notification_get_security_origin: sym!("WKNotificationGetSecurityOrigin"),
            notification_get_alert: sym!("WKNotificationGetAlert"),
            security_origin_copy_to_string: sym!("WKSecurityOriginCopyToString"),
            string_copy_cf_string: sym!("WKStringCopyCFString"),
            dictionary_create: sym!("WKDictionaryCreate"),
            release: sym!("WKRelease"),
        })
    })
    .as_ref()
}

/// WebKit の WKPageRef の中身（型の確認に使う）
#[repr(C)]
struct OpaqueWKPage {
    _private: [u8; 0],
}

// SAFETY: WebKit の宣言（typedef const struct OpaqueWKPage* WKPageRef）と同じエンコーディング
unsafe impl RefEncode for OpaqueWKPage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("OpaqueWKPage", &[]));
}

/// Web ビューの WKPageRef（非公開のメソッド）
fn page_ref(web_view: &WKWebView) -> Ref {
    if !crate::webkit::responds_to(web_view, sel!(_pageRefForTransitionToWKWebView)) {
        return std::ptr::null();
    }
    let page: *const OpaqueWKPage =
        // SAFETY: 確かめた非公開のメソッド。WKPageRef（不透明なポインタ）を返し、所有権は移らない
        unsafe { msg_send![web_view, _pageRefForTransitionToWKWebView] };
    page.cast()
}

/// 表示中の通知
struct Shown {
    /// 通知センターでの識別子
    identifier: String,
    /// 通知を出したページ（WKPageRef）
    page: usize,
}

thread_local! {
    /// 通知を受け取る WebKit の通知マネージャ（WKNotificationManagerRef）
    static MANAGER: Cell<usize> = const { Cell::new(0) };
    /// WebKit の通知 ID ごとの、表示中の通知
    static SHOWN: RefCell<HashMap<u64, Shown>> = RefCell::new(HashMap::new());
    /// スペースの ID ごとの、データストアのデリゲート（データストアはデリゲートを弱参照で持つ）
    static STORE_DELEGATES: RefCell<HashMap<String, Retained<DataStoreDelegate>>> =
        RefCell::new(HashMap::new());
    static CENTER_DELEGATE: RefCell<Option<Retained<NotificationCenterDelegate>>> =
        const { RefCell::new(None) };
    /// エージェントの通知の通し番号（通知の ID を重ねないため）
    static AGENT_SERIAL: Cell<u64> = const { Cell::new(0) };
}

/// エージェントの通知の userInfo に入れる、会話の ID のキー
const SESSION_KEY: &str = "agentSession";

/// ターミナルの通知の userInfo に入れる、通知の番号のキー
const TERMINAL_KEY: &str = "terminal";

/// Web 通知を出せるか（.app から起動していて、WebKit の C API が見つかる）
pub(crate) fn available() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some() && api().is_some()
}

/// Web ビューの通知を受け取り始める（最初の 1 回だけ。全 Web ビューで共通）
pub(crate) fn install(web_view: &WKWebView) {
    if MANAGER.with(Cell::get) != 0 || !available() {
        return;
    }
    let Some(api) = api() else { return };
    let page = page_ref(web_view);
    if page.is_null() {
        return;
    }
    let manager = (api.context_get_notification_manager)((api.page_get_context)(page));
    if manager.is_null() {
        return;
    }
    MANAGER.with(|m| m.set(manager as usize));
    // WebKit は渡した構造体を写して持つ
    let provider = ProviderV0 {
        version: 0,
        client_info: std::ptr::null(),
        show,
        cancel,
        did_destroy_notification,
        add_notification_manager,
        remove_notification_manager,
        notification_permissions,
        clear_notifications,
    };
    (api.manager_set_provider)(manager, &raw const provider);

    ensure_center_delegate();
}

/// 通知センターのデリゲートを入れる（まだなら。通知を押したときの処理と、前面でも出すため）
fn ensure_center_delegate() {
    if CENTER_DELEGATE.with(|d| d.borrow().is_some()) {
        return;
    }
    let delegate = NotificationCenterDelegate::new();
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    CENTER_DELEGATE.with(|d| *d.borrow_mut() = Some(delegate));
}

/// macOS に通知を出す許可を求める（決めてあれば何も尋ねない）
pub(crate) fn request_authorization() {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return;
    }
    let done = RcBlock::new(|_granted: Bool, _error: *mut objc2_foundation::NSError| {});
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &done,
        );
}

/// エージェントの会話についての通知（レシピが終わった・確認を待っているなど）。押すとその会話を開く
pub(crate) fn notify_agent(session: u64, title: &str, body: &str) {
    notify_app(SESSION_KEY, session, title, body);
}

/// ターミナルのコマンドが終わった通知（`serial` は window::terminal_notify の通知の番号）。押すとそのターミナルを出す
pub(crate) fn notify_terminal(serial: u64, title: &str, body: &str) {
    notify_app(TERMINAL_KEY, serial, title, body);
}

/// noctis 自身の通知を出す。userInfo の `key` に `value` を入れ、押したときに読む
fn notify_app(key: &str, value: u64, title: &str, body: &str) {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return;
    }
    ensure_center_delegate();
    request_authorization();
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let user_info = NSDictionary::<NSString, AnyObject>::from_slices(
        &[&*NSString::from_str(key)],
        &[NSNumber::new_u64(value).as_ref()],
    );
    // SAFETY: キーと値の型を消すだけ（NSDictionary<NSString, _> は NSDictionary と同じオブジェクト）
    unsafe {
        let user_info: &NSDictionary = &*(&raw const *user_info).cast::<NSDictionary>();
        content.setUserInfo(user_info);
    }
    let serial = AGENT_SERIAL.with(|s| {
        s.set(s.get() + 1);
        s.get()
    });
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&format!("noctis-{key}-{value}-{serial}")),
        &content,
        None,
    );
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, None);
}

/// スペースで、サイトの通知の許可を記録する。許可したら macOS にも通知を出す許可を求める。
///
/// 開いているほかのページには伝えない（WebKit の通知マネージャはアプリ全体で 1 つなので、
/// 伝えるとほかのスペースのページにも許可が伝わる）。尋ねたページには WebKit が伝える
pub(crate) fn set_permission(space: &str, origin: &str, allowed: bool) {
    site_permissions::set(space, Permission::Notifications, origin, allowed);
    if allowed {
        let done = RcBlock::new(|_granted: Bool, _error: *mut objc2_foundation::NSError| {});
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &done,
            );
    }
}

/// スペースのデータストアに、そのスペースの通知の許可を WebKit に渡すデリゲートを付ける
pub(crate) fn attach_data_store(store: &WKWebsiteDataStore, space: &str) {
    if !crate::webkit::responds_to(store, sel!(set_delegate:)) {
        return;
    }
    let delegate = STORE_DELEGATES.with(|delegates| {
        delegates
            .borrow_mut()
            .entry(space.to_owned())
            .or_insert_with(|| DataStoreDelegate::new(space))
            .clone()
    });
    // SAFETY: 確かめた非公開のセッター（_delegate は弱参照）。delegate は STORE_DELEGATES が持ち続ける
    let () = unsafe { msg_send![store, set_delegate: &*delegate] };
}

/// 通知を出したページのスペース（プライベートウィンドウや見つからないときは None）
fn space_of_page(page: usize) -> Option<String> {
    crate::window::all_controllers()
        .into_iter()
        .find_map(|controller| {
            let web_view =
                controller.find_web_view(|web_view| page_ref(web_view) as usize == page)?;
            controller.space_of(&web_view)
        })
}

/// WKStringRef を NSString にする（`string` は解放する）
fn take_string(api: &Api, string: Ref) -> String {
    if string.is_null() {
        return String::new();
    }
    let ns = (api.string_copy_cf_string)(std::ptr::null(), string);
    (api.release)(string);
    // SAFETY: WKStringCopyCFString は所有権付きの CFString（NSString と同じ）を返す
    unsafe { Retained::from_raw(ns) }.map_or_default(|s| s.to_string())
}

extern "C" fn show(page: Ref, notification: Ref, _client_info: *const c_void) {
    let Some(api) = api() else { return };
    let id = (api.notification_get_id)(notification);
    let title = take_string(api, (api.notification_copy_title)(notification));
    let body = take_string(api, (api.notification_copy_body)(notification));
    let tag = take_string(api, (api.notification_copy_tag)(notification));
    let origin = take_string(
        api,
        (api.security_origin_copy_to_string)((api.notification_get_security_origin)(notification)),
    );
    // 許可していないスペースのページからの通知は出さない
    let Some(space) = space_of_page(page as usize).filter(|space| {
        site_permissions::get(space, Permission::Notifications, &origin) == Some(true)
    }) else {
        return;
    };
    site_permissions::touch(&space, &origin);
    let silent = (api.notification_get_alert)(notification) == ALERT_SILENT;
    // 同じタグの通知は置き換える（Notification API の仕様）
    let identifier = if tag.is_empty() {
        format!("noctis-{id}")
    } else {
        format!("{origin}#{tag}")
    };
    let host = url::Url::parse(&origin)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or(origin.clone());

    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&title));
    content.setSubtitle(&NSString::from_str(&host));
    content.setBody(&NSString::from_str(&body));
    content.setThreadIdentifier(&NSString::from_str(&origin));
    if !silent {
        content.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    let user_info = NSDictionary::<NSString, AnyObject>::from_slices(
        &[&*NSString::from_str("id")],
        &[NSNumber::new_u64(id).as_ref()],
    );
    // SAFETY: キーと値の型を消すだけ（NSDictionary<NSString, _> は NSDictionary と同じオブジェクト）
    unsafe {
        let user_info: &NSDictionary = &*(&raw const *user_info).cast::<NSDictionary>();
        content.setUserInfo(user_info);
    }
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&identifier),
        &content,
        None,
    );
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, None);
    SHOWN.with(|shown| {
        shown.borrow_mut().insert(
            id,
            Shown {
                identifier,
                page: page as usize,
            },
        )
    });
    let manager = MANAGER.with(Cell::get);
    if manager != 0 {
        (api.manager_did_show)(manager as Ref, id);
    }
}

/// ページが通知を閉じた（`notification.close()`）
extern "C" fn cancel(notification: Ref, _client_info: *const c_void) {
    let Some(api) = api() else { return };
    let id = (api.notification_get_id)(notification);
    if let Some(shown) = SHOWN.with(|shown| shown.borrow_mut().remove(&id)) {
        let identifiers = NSArray::from_retained_slice(&[NSString::from_str(&shown.identifier)]);
        UNUserNotificationCenter::currentNotificationCenter()
            .removeDeliveredNotificationsWithIdentifiers(&identifiers);
    }
}

/// 通知のオブジェクトが破棄された（通知センターには残す。押されたらページを開く）
extern "C" fn did_destroy_notification(_notification: Ref, _client_info: *const c_void) {}

extern "C" fn add_notification_manager(_manager: Ref, _client_info: *const c_void) {}

extern "C" fn remove_notification_manager(_manager: Ref, _client_info: *const c_void) {}

extern "C" fn clear_notifications(_ids: Ref, _client_info: *const c_void) {}

/// アプリ全体の許可の一覧。スペースごとの許可はデータストアのデリゲートで渡すので、ここでは空にする
/// （WebKit が WKDictionary を受け取って解放する）
extern "C" fn notification_permissions(_client_info: *const c_void) -> Ref {
    let Some(api) = api() else {
        return std::ptr::null();
    };
    (api.dictionary_create)(std::ptr::null(), std::ptr::null(), 0)
}

/// 通知が押されたら、そのページのタブを前面に出してページに伝える（`click` イベント）
fn notification_clicked(id: u64) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    NSApplication::sharedApplication(mtm).activate();
    let Some(page) = SHOWN.with(|shown| shown.borrow().get(&id).map(|s| s.page)) else {
        return;
    };
    for controller in crate::window::all_controllers() {
        if let Some(tab) = controller.find_tab(|web_view| page_ref(web_view) as usize == page) {
            controller.bring_tab_to_front(tab);
            break;
        }
    }
    if let Some(api) = api()
        && let manager = MANAGER.with(Cell::get)
        && manager != 0
    {
        (api.manager_did_click)(manager as Ref, id);
    }
}

define_class!(
    // SAFETY: NSObject を継承するだけで、dealloc などは上書きしない
    #[unsafe(super(NSObject))]
    // 通知センターはメインスレッド以外からも呼ぶ
    #[thread_kind = AnyThread]
    #[name = "NoctisNotificationCenterDelegate"]
    struct NotificationCenterDelegate;

    unsafe impl NSObjectProtocol for NotificationCenterDelegate {}

    unsafe impl UNUserNotificationCenterDelegate for NotificationCenterDelegate {
        /// noctis が前面にあるときも通知を出す
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            completion_handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            completion_handler.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive_response(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            completion_handler: &block2::DynBlock<dyn Fn()>,
        ) {
            let user_info = response.notification().request().content().userInfo();
            let number = |key: &str| {
                user_info
                    .objectForKey(&*NSString::from_str(key))
                    .and_then(|v| v.downcast::<NSNumber>().ok())
                    .map(|n| n.unsignedLongLongValue())
            };
            let id = number("id");
            let session = number(SESSION_KEY);
            let terminal = number(TERMINAL_KEY);
            // メインスレッドで呼ばれるとは限らないので、メインスレッドで処理する
            let block = RcBlock::new(move || match (session, id) {
                _ if terminal.is_some() => {
                    crate::window::open_notified_terminal(terminal.unwrap_or_default());
                }
                (Some(session), _) => {
                    crate::window::open_agent_session(crate::agent::SessionId::from_raw(session));
                }
                (None, Some(id)) => notification_clicked(id),
                (None, None) => {
                    if let Some(mtm) = MainThreadMarker::new() {
                        NSApplication::sharedApplication(mtm).activate();
                    }
                }
            });
            // SAFETY: ブロックはメインキューでメインスレッドに動き、持つのは通知の ID（u64）だけ
            unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
            completion_handler.call(());
        }
    }
);

impl NotificationCenterDelegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        // SAFETY: ivars を設定した直後の、まだ init していないオブジェクトを NSObject の init で初期化する
        unsafe { msg_send![super(this), init] }
    }
}

/// データストアのデリゲート（WebKit の非公開の _WKWebsiteDataStoreDelegate）。
/// そのスペースの通知の許可を WebKit に渡す
struct DataStoreDelegateIvars {
    space: String,
}

define_class!(
    // SAFETY: NSObject を継承するだけで、dealloc などは上書きしない
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisDataStoreDelegate"]
    #[ivars = DataStoreDelegateIvars]
    struct DataStoreDelegate;

    unsafe impl NSObjectProtocol for DataStoreDelegate {}

    impl DataStoreDelegate {
        /// Web コンテンツのプロセスを始めるときに、WebKit がこのデータストアの通知の許可を尋ねる
        #[unsafe(method_id(notificationPermissionsForWebsiteDataStore:))]
        fn notification_permissions_for_store(
            &self,
            _store: &AnyObject,
        ) -> Retained<NSDictionary<NSString, NSNumber>> {
            let dictionary = NSMutableDictionary::<NSString, NSNumber>::new();
            for (origin, allowed) in
                site_permissions::list(&self.ivars().space, Permission::Notifications)
            {
                dictionary.insert(&*NSString::from_str(&origin), &*NSNumber::new_bool(allowed));
            }
            Retained::into_super(dictionary)
        }
    }
);

impl DataStoreDelegate {
    fn new(space: &str) -> Retained<Self> {
        let mtm = MainThreadMarker::new().expect("データストアはメインスレッドで作る");
        let this = Self::alloc(mtm).set_ivars(DataStoreDelegateIvars {
            space: space.to_owned(),
        });
        // SAFETY: ivars を設定した直後の、まだ init していないオブジェクトを NSObject の init で初期化する
        unsafe { msg_send![super(this), init] }
    }
}
