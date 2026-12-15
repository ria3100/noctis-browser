// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Web 通知（Notification API）を macOS の通知センターに出す。
//!
//! WKWebView には Web 通知を受け取る公開 API がないため、WebKit の C API
//! （WKNotificationManagerSetProvider など。非公開）で通知を受け取り、UNUserNotificationCenter で出す。
//! UNUserNotificationCenter は .app から起動したときしか使えない（scripts/bundle.sh を参照）。
//! サイトごとの許可は NSUserDefaults に保存する。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;

use block2::RcBlock;
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{
    NSArray, NSBundle, NSDictionary, NSMutableDictionary, NSNumber, NSObject, NSObjectProtocol,
    NSOperationQueue, NSString, NSUserDefaults,
};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use objc2_web_kit::{WKSecurityOrigin, WKWebView};

use crate::prompts::forwarding_target;

/// サイトごとの通知の許可を保存する NSUserDefaults のキー（値は { オリジン: 許可したか }）
const PERMISSIONS_KEY: &str = "NotificationPermissions";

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
    manager_did_update_policy: extern "C" fn(Ref, Ref, bool),
    notification_get_id: extern "C" fn(Ref) -> u64,
    notification_copy_title: extern "C" fn(Ref) -> Ref,
    notification_copy_body: extern "C" fn(Ref) -> Ref,
    notification_copy_tag: extern "C" fn(Ref) -> Ref,
    notification_get_security_origin: extern "C" fn(Ref) -> Ref,
    notification_get_alert: extern "C" fn(Ref) -> u32,
    security_origin_copy_to_string: extern "C" fn(Ref) -> Ref,
    security_origin_create_from_string: extern "C" fn(Ref) -> Ref,
    string_copy_cf_string: extern "C" fn(Ref, Ref) -> *mut NSString,
    string_create_with_utf8: extern "C" fn(*const c_char) -> Ref,
    boolean_create: extern "C" fn(bool) -> Ref,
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
            manager_did_update_policy: sym!(
                "WKNotificationManagerProviderDidUpdateNotificationPolicy"
            ),
            notification_get_id: sym!("WKNotificationGetID"),
            notification_copy_title: sym!("WKNotificationCopyTitle"),
            notification_copy_body: sym!("WKNotificationCopyBody"),
            notification_copy_tag: sym!("WKNotificationCopyTag"),
            notification_get_security_origin: sym!("WKNotificationGetSecurityOrigin"),
            notification_get_alert: sym!("WKNotificationGetAlert"),
            security_origin_copy_to_string: sym!("WKSecurityOriginCopyToString"),
            security_origin_create_from_string: sym!("WKSecurityOriginCreateFromString"),
            string_copy_cf_string: sym!("WKStringCopyCFString"),
            string_create_with_utf8: sym!("WKStringCreateWithUTF8CString"),
            boolean_create: sym!("WKBooleanCreate"),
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
    /// サイトごとの許可（NSUserDefaults から読む。一時プロファイルでは保存しない）
    static PERMISSIONS: RefCell<Option<HashMap<String, bool>>> = const { RefCell::new(None) };
    static CENTER_DELEGATE: RefCell<Option<Retained<NotificationCenterDelegate>>> =
        const { RefCell::new(None) };
}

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

    let delegate = NotificationCenterDelegate::new();
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    CENTER_DELEGATE.with(|d| *d.borrow_mut() = Some(delegate));
}

/// 許可の保存に使うオリジンの文字列（例: `https://example.com`、既定以外のポートは `:8080` を付ける）
pub(crate) fn origin_key(origin: &WKSecurityOrigin) -> String {
    let origin = forwarding_target(origin, sel!(host));
    // SAFETY: forwarding_target で host に応答する実体（WKSecurityOrigin）にしてから getter を呼ぶ
    let (protocol, host, port) = unsafe {
        (
            origin.protocol().to_string(),
            origin.host().to_string(),
            origin.port(),
        )
    };
    if port == 0 {
        format!("{protocol}://{host}")
    } else {
        format!("{protocol}://{host}:{port}")
    }
}

/// サイトの通知の許可（まだ尋ねていなければ None）
pub(crate) fn permission(origin: &str) -> Option<bool> {
    with_permissions(|permissions| permissions.get(origin).copied())
}

/// サイトの通知の許可を記録する。許可したら macOS にも通知を出す許可を求める
pub(crate) fn set_permission(origin: &str, allowed: bool) {
    with_permissions(|permissions| {
        permissions.insert(origin.to_owned(), allowed);
    });
    if !crate::profile::is_temporary() {
        let dictionary = NSMutableDictionary::<NSString, NSNumber>::new();
        with_permissions(|permissions| {
            for (origin, allowed) in permissions.iter() {
                dictionary.insert(&*NSString::from_str(origin), &*NSNumber::new_bool(*allowed));
            }
        });
        // SAFETY: NSDictionary<NSString, NSNumber> はプロパティリストとして保存できる値
        unsafe {
            NSUserDefaults::standardUserDefaults()
                .setObject_forKey(Some(&dictionary), &NSString::from_str(PERMISSIONS_KEY));
        }
    }
    // 同じサイトを開いているほかのページにも伝える
    if let Some(api) = api()
        && let manager = MANAGER.with(Cell::get)
        && manager != 0
        && let Ok(origin) = CString::new(origin)
    {
        let string = (api.string_create_with_utf8)(origin.as_ptr());
        let security_origin = (api.security_origin_create_from_string)(string);
        (api.manager_did_update_policy)(manager as Ref, security_origin, allowed);
        (api.release)(security_origin);
        (api.release)(string);
    }
    if allowed {
        let done = RcBlock::new(|_granted: Bool, _error: *mut objc2_foundation::NSError| {});
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &done,
            );
    }
}

fn with_permissions<R>(f: impl FnOnce(&mut HashMap<String, bool>) -> R) -> R {
    PERMISSIONS.with(|permissions| {
        let mut permissions = permissions.borrow_mut();
        let permissions = permissions.get_or_insert_with(load_permissions);
        f(permissions)
    })
}

fn load_permissions() -> HashMap<String, bool> {
    let mut permissions = HashMap::new();
    if crate::profile::is_temporary() {
        return permissions;
    }
    let Some(dictionary) = NSUserDefaults::standardUserDefaults()
        .dictionaryForKey(&NSString::from_str(PERMISSIONS_KEY))
    else {
        return permissions;
    };
    for key in dictionary.allKeys() {
        let Some(value) = dictionary
            .objectForKey(&key)
            .and_then(|v| v.downcast::<NSNumber>().ok())
        else {
            continue;
        };
        permissions.insert(key.to_string(), value.boolValue());
    }
    permissions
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

/// 保存してあるサイトごとの許可（WebKit が WKDictionary を受け取って解放する）
extern "C" fn notification_permissions(_client_info: *const c_void) -> Ref {
    let Some(api) = api() else {
        return std::ptr::null();
    };
    let entries: Vec<(CString, bool)> = with_permissions(|permissions| {
        permissions
            .iter()
            .filter_map(|(origin, allowed)| Some((CString::new(origin.as_str()).ok()?, *allowed)))
            .collect()
    });
    let keys: Vec<Ref> = entries
        .iter()
        .map(|(origin, _)| (api.string_create_with_utf8)(origin.as_ptr()))
        .collect();
    let values: Vec<Ref> = entries
        .iter()
        .map(|(_, allowed)| (api.boolean_create)(*allowed))
        .collect();
    let dictionary = (api.dictionary_create)(keys.as_ptr(), values.as_ptr(), keys.len());
    for item in keys.into_iter().chain(values) {
        (api.release)(item);
    }
    dictionary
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
            let id = user_info
                .objectForKey(&*NSString::from_str("id"))
                .and_then(|v| v.downcast::<NSNumber>().ok())
                .map(|n| n.unsignedLongLongValue());
            // メインスレッドで呼ばれるとは限らないので、メインスレッドで処理する
            let block = RcBlock::new(move || match id {
                Some(id) => notification_clicked(id),
                None => {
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
