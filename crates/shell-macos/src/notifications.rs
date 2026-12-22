// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Delivers Web Notifications (Notification API) to the macOS Notification Center.
//!
//! WKWebView has no public API for receiving web notifications, so this uses WebKit's private C API
//! (WKNotificationManagerSetProvider etc.) and posts them via UNUserNotificationCenter, which only works
//! when launched from a .app (see scripts/bundle.sh). Per-site permissions are stored per profile in site_permissions.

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
use crate::space::ProfileId;

type Ref = *const c_void;

/// `WKNotificationProviderV0` from WKNotificationProvider.h.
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

/// C API functions, looked up in WebKit.framework at runtime.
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

/// The silent value of `WKNotificationAlert`.
const ALERT_SILENT: u32 = 1;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// dlsym's RTLD_DEFAULT: search all loaded images.
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

#[expect(
    clippy::missing_transmute_annotations,
    reason = "the function types come from the Api field declarations"
)]
fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        macro_rules! sym {
            ($name:literal) => {{
                let name = CStr::from_bytes_with_nul(concat!($name, "\0").as_bytes()).ok()?;
                // SAFETY: name is a NUL-terminated C string; looks the symbol up in the already-loaded WebKit.
                let f = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
                if f.is_null() {
                    return None;
                }
                // SAFETY: The Api field types match the WebKit C API declarations (WK*.h).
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

/// Pointee of WebKit's WKPageRef, used for type encoding checks.
#[repr(C)]
struct OpaqueWKPage {
    _private: [u8; 0],
}

// SAFETY: Matches WebKit's declaration `typedef const struct OpaqueWKPage* WKPageRef`.
unsafe impl RefEncode for OpaqueWKPage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("OpaqueWKPage", &[]));
}

/// The web view's WKPageRef, via a private method; null if unavailable.
/// Forgets the notifications of a closing page: a later page can reuse its address, and a click
/// would then bring that page's tab forward.
pub(crate) fn forget_page(web_view: &WKWebView) {
    let page = page_ref(web_view) as usize;
    if page != 0 {
        SHOWN.with(|shown| shown.borrow_mut().retain(|_, s| s.page != page));
    }
}

fn page_ref(web_view: &WKWebView) -> Ref {
    if !crate::webkit::responds_to(web_view, sel!(_pageRefForTransitionToWKWebView)) {
        return std::ptr::null();
    }
    let page: *const OpaqueWKPage =
        // SAFETY: The private method was checked to exist; it returns an opaque, unowned WKPageRef.
        unsafe { msg_send![web_view, _pageRefForTransitionToWKWebView] };
    page.cast()
}

struct Shown {
    identifier: String,
    /// WKPageRef of the posting page.
    page: usize,
}

thread_local! {
    static MANAGER: Cell<usize> = const { Cell::new(0) };
    static SHOWN: RefCell<HashMap<u64, Shown>> = RefCell::new(HashMap::new());
    /// Keyed by profile; data stores hold their delegate weakly.
    static STORE_DELEGATES: RefCell<HashMap<ProfileId, Retained<DataStoreDelegate>>> =
        RefCell::new(HashMap::new());
    static CENTER_DELEGATE: RefCell<Option<Retained<NotificationCenterDelegate>>> =
        const { RefCell::new(None) };
    /// Serial number that keeps app notification identifiers unique.
    static AGENT_SERIAL: Cell<u64> = const { Cell::new(0) };
}

const SESSION_KEY: &str = "agentSession";

const TERMINAL_KEY: &str = "terminal";

pub(crate) fn available() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some() && api().is_some()
}

/// Starts receiving web notifications. Runs once; the manager is shared by all web views.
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
    // WebKit copies the provider struct.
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

/// Needed for click handling and showing notifications while frontmost.
fn ensure_center_delegate() {
    if CENTER_DELEGATE.with(|d| d.borrow().is_some()) {
        return;
    }
    let delegate = NotificationCenterDelegate::new();
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    CENTER_DELEGATE.with(|d| *d.borrow_mut() = Some(delegate));
}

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

/// Clicking opens the chat.
pub(crate) fn notify_agent(session: u64, title: &str, body: &str) {
    notify_app(SESSION_KEY, session, title, body);
}

/// `serial` comes from window::terminal_notify. Clicking shows the terminal.
pub(crate) fn notify_terminal(serial: u64, title: &str, body: &str) {
    notify_app(TERMINAL_KEY, serial, title, body);
}

/// `value` is stored under userInfo `key` and read back on click.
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
    // SAFETY: Only erases generic types; NSDictionary<NSString, _> is the same object as NSDictionary.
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

/// Records a site's notification permission in a profile and, if allowed, requests macOS permission.
///
/// Other open pages are not told: WebKit's notification manager is app-wide, so that would leak the
/// permission into other profiles. WebKit informs the requesting page itself.
pub(crate) fn set_permission(profile: &ProfileId, origin: &str, allowed: bool) {
    site_permissions::set(profile, Permission::Notifications, origin, allowed);
    if allowed {
        request_authorization();
    }
}

pub(crate) fn attach_data_store(store: &WKWebsiteDataStore, profile: &ProfileId) {
    if !crate::webkit::responds_to(store, sel!(set_delegate:)) {
        return;
    }
    let delegate = STORE_DELEGATES.with(|delegates| {
        delegates
            .borrow_mut()
            .entry(profile.clone())
            .or_insert_with(|| DataStoreDelegate::new(profile))
            .clone()
    });
    // SAFETY: Checked private setter (`_delegate` is weak); STORE_DELEGATES keeps the delegate alive.
    let () = unsafe { msg_send![store, set_delegate: &*delegate] };
}

fn profile_of_page(page: usize) -> Option<ProfileId> {
    crate::window::all_controllers()
        .into_iter()
        .find_map(|controller| {
            let web_view =
                controller.find_web_view(|web_view| page_ref(web_view) as usize == page)?;
            controller
                .data_scope_of(&web_view)
                .as_ref()
                .and_then(crate::space::DataScope::profile)
                .cloned()
        })
}

/// Converts a WKStringRef to a String and releases `string`.
fn take_string(api: &Api, string: Ref) -> String {
    if string.is_null() {
        return String::new();
    }
    let ns = (api.string_copy_cf_string)(std::ptr::null(), string);
    (api.release)(string);
    // SAFETY: WKStringCopyCFString returns an owned CFString, toll-free bridged to NSString.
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
    // Drop notifications from pages whose profile has not allowed the origin.
    let Some(profile) = profile_of_page(page as usize).filter(|profile| {
        site_permissions::get(profile, Permission::Notifications, &origin) == Some(true)
    }) else {
        return;
    };
    site_permissions::touch(&profile, &origin);
    let silent = (api.notification_get_alert)(notification) == ALERT_SILENT;
    // Notifications with the same tag replace each other (Notification API spec).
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
    // SAFETY: Only erases generic types; NSDictionary<NSString, _> is the same object as NSDictionary.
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
    for controller in crate::window::all_controllers() {
        if let Some(tab) = controller.find_tab(|web_view| page_ref(web_view) == page) {
            controller.site_notification_posted(tab);
            break;
        }
    }
}

extern "C" fn cancel(notification: Ref, _client_info: *const c_void) {
    let Some(api) = api() else { return };
    let id = (api.notification_get_id)(notification);
    if let Some(shown) = SHOWN.with(|shown| shown.borrow_mut().remove(&id)) {
        let identifiers = NSArray::from_retained_slice(&[NSString::from_str(&shown.identifier)]);
        UNUserNotificationCenter::currentNotificationCenter()
            .removeDeliveredNotificationsWithIdentifiers(&identifiers);
    }
}

/// Notification object destroyed; keep it in Notification Center so a click can still open the page.
extern "C" fn did_destroy_notification(_notification: Ref, _client_info: *const c_void) {}

extern "C" fn add_notification_manager(_manager: Ref, _client_info: *const c_void) {}

extern "C" fn remove_notification_manager(_manager: Ref, _client_info: *const c_void) {}

extern "C" fn clear_notifications(_ids: Ref, _client_info: *const c_void) {}

/// App-wide permission list. Kept empty because per-profile permissions go through the data store
/// delegate. WebKit takes ownership of the returned WKDictionary.
extern "C" fn notification_permissions(_client_info: *const c_void) -> Ref {
    let Some(api) = api() else {
        return std::ptr::null();
    };
    (api.dictionary_create)(std::ptr::null(), std::ptr::null(), 0)
}

/// Brings the page's tab to front and dispatches the `click` event.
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
    // SAFETY: Subclasses NSObject without overriding dealloc.
    #[unsafe(super(NSObject))]
    // Notification Center may call from any thread.
    #[thread_kind = AnyThread]
    #[name = "NoctisNotificationCenterDelegate"]
    struct NotificationCenterDelegate;

    unsafe impl NSObjectProtocol for NotificationCenterDelegate {}

    unsafe impl UNUserNotificationCenterDelegate for NotificationCenterDelegate {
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
            // May be called off the main thread, so dispatch to it.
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
            // SAFETY: The block runs on the main thread via the main queue and captures only u64 values.
            unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
            completion_handler.call(());
        }
    }
);

impl NotificationCenterDelegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        // SAFETY: Initializes the freshly allocated object (ivars already set) with NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}

/// Delegate for WebKit's private `_WKWebsiteDataStoreDelegate`; supplies the profile's notification permissions.
struct DataStoreDelegateIvars {
    profile: ProfileId,
}

define_class!(
    // SAFETY: Subclasses NSObject without overriding dealloc.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisDataStoreDelegate"]
    #[ivars = DataStoreDelegateIvars]
    struct DataStoreDelegate;

    unsafe impl NSObjectProtocol for DataStoreDelegate {}

    impl DataStoreDelegate {
        /// WebKit asks for the store's notification permissions when starting a web content process.
        #[unsafe(method_id(notificationPermissionsForWebsiteDataStore:))]
        fn notification_permissions_for_store(
            &self,
            _store: &AnyObject,
        ) -> Retained<NSDictionary<NSString, NSNumber>> {
            let dictionary = NSMutableDictionary::<NSString, NSNumber>::new();
            for (origin, allowed) in
                site_permissions::list(&self.ivars().profile, Permission::Notifications)
            {
                dictionary.insert(&*NSString::from_str(&origin), &*NSNumber::new_bool(allowed));
            }
            Retained::into_super(dictionary)
        }
    }
);

impl DataStoreDelegate {
    fn new(profile: &ProfileId) -> Retained<Self> {
        let mtm = MainThreadMarker::new().expect("data stores are created on the main thread");
        let this = Self::alloc(mtm).set_ivars(DataStoreDelegateIvars {
            profile: profile.clone(),
        });
        // SAFETY: Initializes the freshly allocated object (ivars already set) with NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}
