// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Connection security: certificate error pages, user-approved certificate exceptions, and the
//! address bar lock icon. An exception covers only the certificate shown for that host, in the
//! data store (a profile's or a private window's) where it was accepted, and lasts until the app quits.

use crate::cocoa::{NavigationActionExt, WebViewExt};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

use objc2::encode::{Encoding, RefEncode};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{Message, msg_send};
use objc2_foundation::{
    NSArray, NSData, NSError, NSInteger, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLCredential, NSURLErrorServerCertificateHasBadDate,
    NSURLErrorServerCertificateHasUnknownRoot, NSURLErrorServerCertificateNotYetValid,
    NSURLErrorServerCertificateUntrusted,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationType, WKWebView, WKWebsiteDataStore,
};

use crate::prompts::forwarding_target;
use crate::window::WindowController;

/// Link target of "show anyway" on the error page. Pages cannot open it; Noctis intercepts it.
pub(crate) const PROCEED_SCHEME: &str = "noctis-proceed-insecure";

/// Pointee of Security.framework's `SecTrustRef`, for type checking.
#[repr(C)]
struct OpaqueSecTrust {
    _private: [u8; 0],
}

// SAFETY: Matches the Security.framework declaration `typedef struct __SecTrust *SecTrustRef`.
unsafe impl RefEncode for OpaqueSecTrust {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__SecTrust", &[]));
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    /// Returns a +1 CFArray.
    fn SecTrustCopyCertificateChain(trust: *const OpaqueSecTrust) -> *mut NSArray<AnyObject>;
    /// Returns a +1 CFData with the DER bytes.
    fn SecCertificateCopyData(certificate: *const AnyObject) -> *mut NSData;
}

// For SFCertificatePanel.
#[link(name = "SecurityInterface", kind = "framework")]
unsafe extern "C" {}

/// Certificate error currently shown in a web view, from the load that failed (not from the
/// warning page, which the page's scripts could change).
struct PendingError {
    /// Tells this error apart from a later one in the same web view.
    id: u64,
    url: String,
    /// `host:port`
    host: String,
    /// DER
    certificate: Vec<u8>,
    /// The warning page's load; any other load in the web view drops the error.
    navigation: Option<Retained<WKNavigation>>,
}

/// "Show anyway" was clicked on the warning page for `host`; the exception is stored only if the
/// user confirms and the warning is still shown (`proceed`).
pub(crate) struct ProceedRequest {
    key: usize,
    id: u64,
    /// Host name of the failed load, for the confirmation.
    pub(crate) host: String,
}

thread_local! {
    /// Keyed by web view address.
    static PENDING: RefCell<HashMap<usize, PendingError>> = RefCell::new(HashMap::new());
    static NEXT_ERROR_ID: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static EXCEPTIONS: RefCell<Vec<Exception>> = const { RefCell::new(Vec::new()) };
}

/// A certificate the user accepted for `host:port` in one data store.
struct Exception {
    store: Weak<WKWebsiteDataStore>,
    host: String,
    /// DER
    certificate: Vec<u8>,
}

fn data_store(web_view: &WKWebView) -> Retained<WKWebsiteDataStore> {
    // SAFETY: Reads the web view's configuration and its data store.
    unsafe { web_view.configuration().websiteDataStore() }
}

/// DER of the certificate accepted for `host` in `web_view`'s data store.
fn exception(web_view: &WKWebView, host: &str) -> Option<Vec<u8>> {
    let store = data_store(web_view);
    EXCEPTIONS.with(|exceptions| {
        exceptions
            .borrow()
            .iter()
            .find(|e| {
                e.host == host
                    && e.store
                        .load()
                        .is_some_and(|s| crate::ui::is_same_object(&*s, &*store))
            })
            .map(|e| e.certificate.clone())
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// Not a website (new tab, file, ...).
    None,
    Secure,
    NotEncrypted,
    /// HTTPS, but some subresources loaded unencrypted.
    MixedContent,
    /// Certificate not verified: the error page, or a page shown after the user accepted it.
    CertificateError,
}

/// `host:port`, including the default port.
fn host_key(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    Some(exception_key(url.host_str()?, url.port_or_known_default()?))
}

/// `host:port` with IPv6 literals unbracketed, as `NSURLProtectionSpace` reports them.
fn exception_key(host: &str, port: impl std::fmt::Display) -> String {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    format!("{}:{port}", host.to_ascii_lowercase())
}

fn web_view_key(web_view: &WKWebView) -> usize {
    std::ptr::from_ref::<WKWebView>(web_view) as usize
}

/// URL of the page on screen, not of a load in flight.
fn current_url(web_view: &WKWebView) -> Option<String> {
    crate::page_url::committed(web_view)
}

/// DER of the server (leaf) certificate.
fn leaf_certificate(trust: *const OpaqueSecTrust) -> Option<Vec<u8>> {
    if trust.is_null() {
        return None;
    }
    // SAFETY: Takes ownership of a +1 CFArray, toll-free bridged to NSArray.
    let chain = unsafe { Retained::from_raw(SecTrustCopyCertificateChain(trust)) }?;
    let leaf = chain.firstObject()?;
    // SAFETY: Takes ownership of a +1 CFData (bridged to NSData); `leaf` is a valid certificate.
    let data = unsafe { Retained::from_raw(SecCertificateCopyData(&raw const *leaf)) }?;
    Some(data.to_vec())
}

/// The reason shown on the error page if `code` is a certificate error the user may bypass.
fn certificate_error_reason(code: NSInteger) -> Option<String> {
    let reason = if code == NSURLErrorServerCertificateHasBadDate {
        tr!("pages-certificate-expired")
    } else if code == NSURLErrorServerCertificateUntrusted {
        tr!("pages-certificate-untrusted")
    } else if code == NSURLErrorServerCertificateHasUnknownRoot {
        tr!("pages-certificate-unknown-root")
    } else if code == NSURLErrorServerCertificateNotYetValid {
        tr!("pages-certificate-not-yet-valid")
    } else {
        return None;
    };
    Some(reason)
}

/// HTML of the error page if `error` is a bypassable certificate error.
pub(crate) fn certificate_error_page(web_view: &WKWebView, error: &NSError) -> Option<String> {
    let reason = certificate_error_reason(error.code())?;
    let user_info = error.userInfo();
    let url = user_info
        .objectForKey(&NSString::from_str("NSErrorFailingURLKey"))
        .and_then(|value| value.downcast::<NSURL>().ok())
        .and_then(|url| url.absoluteString())?
        .to_string();
    let trust =
        user_info.objectForKey(&NSString::from_str("NSURLErrorFailingURLPeerTrustErrorKey"))?;
    let certificate = leaf_certificate(Retained::as_ptr(&trust).cast())?;
    let host = host_key(&url)?;
    let display_host = url::Url::parse(&url).ok()?.host_str()?.to_owned();
    let id = NEXT_ERROR_ID.with(|next| {
        next.set(next.get() + 1);
        next.get()
    });
    PENDING.with(|pending| {
        pending.borrow_mut().insert(
            web_view_key(web_view),
            PendingError {
                id,
                url,
                host,
                certificate,
                navigation: None,
            },
        )
    });
    let text = noctis_core::page::CertificateErrorText {
        title: tr!("pages-certificate-title"),
        message: tr!(
            "pages-certificate-message",
            host = display_host,
            reason = reason
        ),
        warning: tr!("pages-certificate-warning"),
        back: tr!("pages-back"),
        proceed: tr!("pages-certificate-proceed"),
    };
    Some(noctis_core::page::certificate_error_page(
        &text,
        &format!("{PROCEED_SCHEME}:"),
    ))
}

/// HTML of the page shown when a load fails with `description`.
pub(crate) fn error_page(description: &str) -> String {
    noctis_core::page::error_page(&tr!("pages-error-title"), description)
}

/// HTML of the page shown for a connection to a port WebKit refuses.
pub(crate) fn blocked_port_page(port: u16) -> String {
    error_page(&tr!("pages-blocked-port", port = port))
}

pub(crate) fn forget(web_view: &WKWebView) {
    PENDING.with(|pending| pending.borrow_mut().remove(&web_view_key(web_view)));
}

/// Whether the load `navigation` is the warning page's own (`warning`), the only load that keeps a
/// recorded error. Compared by identity; the warning's navigation is held, so its address is not
/// reused meanwhile.
fn is_warning_load<T>(warning: Option<*const T>, navigation: Option<*const T>) -> bool {
    warning.is_some() && warning == navigation
}

/// The warning page for the error just recorded in `web_view` loads with `navigation`.
pub(crate) fn warning_page_loading(web_view: &WKWebView, navigation: Option<&WKNavigation>) {
    PENDING.with(|pending| {
        if let Some(error) = pending.borrow_mut().get_mut(&web_view_key(web_view)) {
            error.navigation = navigation.map(Message::retain);
        }
    });
}

/// A main frame load started or committed in `web_view`: unless it is the warning page's own
/// load, the warning is gone, even if the load is for the same URL.
pub(crate) fn navigation_changed(web_view: &WKWebView, navigation: Option<&WKNavigation>) {
    let id = navigation.map(std::ptr::from_ref);
    PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        let key = web_view_key(web_view);
        if pending.get(&key).is_some_and(|error| {
            !is_warning_load(error.navigation.as_deref().map(std::ptr::from_ref), id)
        }) {
            pending.remove(&key);
        }
    });
}

/// Whether `web_view` shows the warning page for a certificate error.
pub(crate) fn shows_certificate_warning(web_view: &WKWebView) -> bool {
    let url = current_url(web_view);
    PENDING.with(|pending| {
        pending
            .borrow()
            .get(&web_view_key(web_view))
            .is_some_and(|error| url.as_deref() == Some(error.url.as_str()))
    })
}

/// "Show anyway" on the warning page: a main-frame link click in the web view showing it.
pub(crate) fn proceed_request(
    web_view: &WKWebView,
    action: &WKNavigationAction,
) -> Option<ProceedRequest> {
    let clicked = action.navigation_type() == WKNavigationType::LinkActivated
        // SAFETY: Reads targetFrame and calls isMainFrame on the WKFrameInfo that responds to it.
        && unsafe { action.targetFrame() }.is_some_and(|frame| unsafe {
            forwarding_target(&*frame, objc2::sel!(isMainFrame)).isMainFrame()
        });
    if !clicked || !shows_certificate_warning(web_view) {
        return None;
    }
    let key = web_view_key(web_view);
    PENDING.with(|pending| {
        let pending = pending.borrow();
        let error = pending.get(&key)?;
        Some(ProceedRequest {
            key,
            id: error.id,
            host: url::Url::parse(&error.url).ok()?.host_str()?.to_owned(),
        })
    })
}

/// The user confirmed `request`: adds the certificate exception and loads the original page, if
/// the same warning is still shown in `web_view`.
pub(crate) fn proceed(web_view: &WKWebView, request: &ProceedRequest) {
    if request.key != web_view_key(web_view) || !shows_certificate_warning(web_view) {
        return;
    }
    let Some(pending) = PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        if pending
            .get(&request.key)
            .is_some_and(|e| e.id == request.id)
        {
            pending.remove(&request.key)
        } else {
            None
        }
    }) else {
        return;
    };
    let store = data_store(web_view);
    EXCEPTIONS.with(|exceptions| {
        let mut exceptions = exceptions.borrow_mut();
        exceptions.retain(|e| {
            e.store.load().is_some_and(|s| {
                !(crate::ui::is_same_object(&*s, &*store) && e.host == pending.host)
            })
        });
        exceptions.push(Exception {
            store: Weak::from_retained(&store),
            host: pending.host.clone(),
            certificate: pending.certificate,
        });
    });
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&pending.url)) {
        web_view.load_url(&url);
    }
}

/// Credential that continues the connection if the server presents a user-accepted certificate.
pub(crate) fn server_trust_credential(
    web_view: &WKWebView,
    challenge: &NSURLAuthenticationChallenge,
) -> Option<Retained<NSURLCredential>> {
    let challenge = forwarding_target(challenge, objc2::sel!(protectionSpace));
    let space = challenge.protectionSpace();
    let space = forwarding_target(&*space, objc2::sel!(host));
    let method = space.authenticationMethod();
    // SAFETY: Reads a constant defined by Foundation.
    if !method.isEqualToString(unsafe { objc2_foundation::NSURLAuthenticationMethodServerTrust }) {
        return None;
    }
    let host = exception_key(&space.host().to_string(), space.port());
    let expected = exception(web_view, &host)?;
    // SAFETY: NSURLProtectionSpace's serverTrust returns an unowned SecTrustRef.
    let trust: *const OpaqueSecTrust = unsafe { msg_send![&*space, serverTrust] };
    if leaf_certificate(trust)? != expected {
        return None;
    }
    let class = AnyClass::get(c"NSURLCredential")?;
    // SAFETY: `trust` is a valid SecTrustRef (its certificate was read above);
    // credentialForTrust: returns an NSURLCredential.
    unsafe { msg_send![class, credentialForTrust: trust] }
}

/// The indicator for the page in `web_view`.
pub(crate) fn page_indicator(web_view: &WKWebView) -> Option<Indicator> {
    let url = current_url(web_view)?;
    indicator(state(web_view), &url)
}

pub(crate) fn state(web_view: &WKWebView) -> State {
    let Some(url) = current_url(web_view) else {
        return State::None;
    };
    let is_error_page = PENDING.with(|pending| {
        pending
            .borrow()
            .get(&web_view_key(web_view))
            .is_some_and(|p| p.url == url)
    });
    if is_error_page {
        return State::CertificateError;
    }
    if let Some(state) = scheme_state(&url) {
        return state;
    }
    if host_key(&url).is_some_and(|host| exception(web_view, &host).is_some()) {
        return State::CertificateError;
    }
    // SAFETY: hasOnlySecureContent is a no-argument getter on WKWebView.
    if unsafe { web_view.hasOnlySecureContent() } {
        State::Secure
    } else {
        State::MixedContent
    }
}

/// The state decided by the scheme alone: only `https` pages need a closer look (`None`); Noctis's
/// own pages, files and blank pages are not websites and show no lock.
fn scheme_state(url: &str) -> Option<State> {
    if url.starts_with("http://") {
        Some(State::NotEncrypted)
    } else if url.starts_with("https://") {
        None
    } else {
        Some(State::None)
    }
}

/// The address bar's lock or warning triangle.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Indicator {
    pub(crate) symbol: &'static str,
    /// Accessibility description.
    pub(crate) label: String,
    /// Drawn in the warning color.
    pub(crate) warns: bool,
}

/// The indicator for the page at `url` in `state`.
pub(crate) fn indicator(state: State, url: &str) -> Option<Indicator> {
    let (symbol, label) = symbol(state)?;
    let warns = match state {
        State::None | State::Secure => false,
        // Unencrypted traffic to this Mac itself does not cross a network.
        State::NotEncrypted => !on_this_mac(url),
        State::MixedContent | State::CertificateError => true,
    };
    Some(Indicator {
        symbol,
        label,
        warns,
    })
}

/// Whether the host of `url` is this Mac itself: `localhost`, a name under it, or a loopback
/// address.
fn on_this_mac(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    match url.host() {
        Some(url::Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            name == "localhost" || name.ends_with(".localhost")
        }
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// SF Symbol name and accessibility description for `state`.
fn symbol(state: State) -> Option<(&'static str, String)> {
    match state {
        State::None => None,
        State::Secure => Some(("lock.fill", tr!("privacy-connection-secure"))),
        State::NotEncrypted | State::MixedContent | State::CertificateError => Some((
            "exclamationmark.triangle.fill",
            tr!("privacy-connection-not-secure"),
        )),
    }
}

impl WindowController {
    /// Asks before storing the certificate exception that "show anyway" requests. Cancel is the
    /// default; nothing is stored if the tab moves on or closes meanwhile (`proceed`).
    pub(crate) fn confirm_certificate_exception(
        &self,
        web_view: &WKWebView,
        request: ProceedRequest,
    ) {
        let web_view = Weak::new(web_view);
        let confirmation = exception_confirmation(&request.host);
        self.confirm(&confirmation, move |reply| {
            if reply.confirmed
                && let Some(web_view) = web_view.load()
            {
                proceed(&web_view, &request);
            }
        });
    }

    pub(crate) fn present_security_info(&self, web_view: &WKWebView) {
        let state = state(web_view);
        let host = current_url(web_view)
            .and_then(|url| url::Url::parse(&url).ok()?.host_str().map(str::to_owned))
            .unwrap_or_default();
        let Some((title, message)) = security_text(state, &host) else {
            return;
        };
        self.present_security_sheet(web_view, title, message, state);
    }

    /// The security info as a Swift sheet. It tells about the page shown when it opened, so it is
    /// withdrawn once `web_view` shows another page, and its choices apply to that page's site.
    fn present_security_sheet(
        &self,
        web_view: &WKWebView,
        title: String,
        message: String,
        state: State,
    ) {
        forget_security_sheet(web_view);
        let mut confirmation =
            security_confirmation(title, message, has_certificate(web_view, state));
        if let Some((profile, origin)) = self.site_permission_target(web_view) {
            confirmation =
                crate::window::site_info::with_permission_choices(confirmation, profile, origin);
        }
        let url = current_url(web_view);
        let this = Weak::from_retained(&self.retain());
        let page = Weak::new(web_view);
        let shown = self.confirm(&confirmation, move |reply| {
            if reply.alternate
                && let (Some(this), Some(web_view)) = (this.load(), page.load())
                && current_url(&web_view) == url
            {
                this.show_certificate(&web_view);
            }
        });
        if let Some(shown) = shown {
            SECURITY_SHEETS.with(|sheets| {
                sheets.borrow_mut().insert(web_view_key(web_view), shown);
            });
        }
    }

    fn show_certificate(&self, web_view: &WKWebView) {
        let Some(window) = self.window() else {
            return;
        };
        // SAFETY: WKWebView's serverTrust returns an unowned SecTrustRef, or NULL.
        let trust: *const OpaqueSecTrust = unsafe { msg_send![web_view, serverTrust] };
        let Some(class) = AnyClass::get(c"SFCertificatePanel") else {
            return;
        };
        if trust.is_null() {
            return;
        }
        // SAFETY: The SFCertificatePanel class exists and `trust` is non-null. Argument types
        // follow the SecurityInterface declaration (no delegate/didEndSelector, null contextInfo).
        unsafe {
            let panel: Retained<AnyObject> = msg_send![class, sharedCertificatePanel];
            let _: () = msg_send![
                &*panel,
                beginSheetForWindow: window,
                modalDelegate: Option::<&AnyObject>::None,
                didEndSelector: Option::<Sel>::None,
                contextInfo: std::ptr::null_mut::<c_void>(),
                trust: trust,
                showGroup: true
            ];
        }
    }
}

thread_local! {
    /// The security info sheet last opened for each web view.
    static SECURITY_SHEETS: RefCell<HashMap<usize, Rc<crate::sheet::Shown>>> =
        RefCell::new(HashMap::new());
}

/// `web_view` shows another page or is closing: what its security info sheet says no longer holds.
pub(crate) fn forget_security_sheet(web_view: &WKWebView) {
    let shown = SECURITY_SHEETS.with(|sheets| sheets.borrow_mut().remove(&web_view_key(web_view)));
    if let Some(shown) = shown {
        shown.withdraw();
    }
}

/// The security info's title and explanation; `None` for pages that are not websites.
fn security_text(state: State, host: &str) -> Option<(String, String)> {
    Some(match state {
        State::None => return None,
        State::Secure => (
            tr!("privacy-security-secure", host = host),
            tr!("privacy-security-secure-message"),
        ),
        State::NotEncrypted => (
            tr!("privacy-security-not-secure", host = host),
            tr!("privacy-security-not-encrypted-message"),
        ),
        State::MixedContent => (
            tr!("privacy-security-mixed", host = host),
            tr!("privacy-security-mixed-message"),
        ),
        State::CertificateError => (
            tr!("privacy-security-not-secure", host = host),
            tr!("privacy-security-certificate-message"),
        ),
    })
}

fn has_certificate(web_view: &WKWebView, state: State) -> bool {
    // SAFETY: WKWebView's serverTrust returns an unowned SecTrustRef, or NULL.
    let trust: *const OpaqueSecTrust = unsafe { msg_send![web_view, serverTrust] };
    state != State::NotEncrypted && !trust.is_null()
}

fn security_confirmation(
    title: String,
    message: String,
    can_show_certificate: bool,
) -> crate::sheet::Confirmation {
    let confirmation =
        crate::sheet::Confirmation::notice(title, tr!("privacy-ok")).message(message);
    if can_show_certificate {
        confirmation.alternate(tr!("privacy-show-certificate"))
    } else {
        confirmation
    }
}

/// Trusting a certificate the system rejected, for `host`.
fn exception_confirmation(host: &str) -> crate::sheet::Confirmation {
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Destructive,
        tr!("privacy-certificate-exception-title", host = host),
        tr!("privacy-certificate-exception-confirm"),
        tr!("privacy-cancel"),
    )
    .message(tr!("privacy-certificate-exception-message", host = host))
}

#[cfg(test)]
mod tests {
    #[test]
    fn certificate_exceptions_name_the_host_and_default_to_cancel() {
        let c = super::exception_confirmation("bad.example.com");
        assert_eq!(c.kind, crate::sheet::Kind::Destructive);
        assert!(c.title.contains("bad.example.com"), "{}", c.title);
    }

    use super::*;

    #[test]
    fn security_info_names_the_host_and_offers_the_certificate_only_with_one() {
        let host = "a-very-long-label.example.com";
        assert!(security_text(State::None, host).is_none());
        for state in [
            State::Secure,
            State::NotEncrypted,
            State::MixedContent,
            State::CertificateError,
        ] {
            let (title, message) = security_text(state, host).expect("a website");
            assert!(title.contains(host), "{title}");
            let with = security_confirmation(title.clone(), message.clone(), true);
            assert_eq!(with.kind, crate::sheet::Kind::Notice);
            assert!(with.alternate.is_some());
            assert!(
                security_confirmation(title, message, false)
                    .alternate
                    .is_none()
            );
        }
    }

    #[test]
    fn only_websites_get_a_lock_or_a_warning() {
        for url in [
            "noctis://settings",
            "noctis://settings/privacy",
            "about:blank",
            "file:///Users/me/a.html",
            "blob:https://example.com/1",
            "data:text/html,hi",
        ] {
            assert_eq!(scheme_state(url), Some(State::None), "{url}");
        }
        assert_eq!(
            scheme_state("http://example.com/"),
            Some(State::NotEncrypted)
        );
        assert_eq!(scheme_state("https://example.com/"), None);
        assert!(symbol(State::None).is_none());
    }

    #[test]
    fn unencrypted_pages_warn_unless_they_are_on_this_mac() {
        let warns = |state, url| indicator(state, url).expect("a website").warns;
        for url in [
            "http://localhost/",
            "http://LOCALHOST:3000/a",
            "http://localhost./",
            "http://app.localhost:8080/",
            "http://127.0.0.1/",
            "http://127.1.2.3:8000/",
            "http://[::1]:3000/",
        ] {
            assert!(!warns(State::NotEncrypted, url), "{url}");
            assert!(warns(State::MixedContent, url), "{url}");
            assert!(warns(State::CertificateError, url), "{url}");
        }
        for url in [
            "http://example.com/",
            "http://localhost.example.com/",
            "http://127.0.0.1.example.com/",
            "http://notlocalhost/",
            "http://localhost@example.com/",
            "http://example.com/?http://localhost/",
            "http://192.168.1.10/",
            "http://0.0.0.0/",
            "http://[::2]/",
        ] {
            assert!(warns(State::NotEncrypted, url), "{url}");
        }
        assert!(!warns(State::Secure, "https://example.com/"));
        assert!(indicator(State::None, "about:blank").is_none());
    }

    #[test]
    fn only_the_warning_page_load_keeps_the_error() {
        let (a, b) = (1u8, 2u8);
        let (a, b): (*const u8, *const u8) = (&raw const a, &raw const b);
        assert!(is_warning_load(Some(a), Some(a)));
        assert!(!is_warning_load(Some(a), Some(b)));
        assert!(!is_warning_load(Some(a), None));
        assert!(!is_warning_load::<u8>(None, None));
        assert!(!is_warning_load(None, Some(a)));
    }

    #[test]
    fn exception_keys_include_the_port() {
        assert_eq!(
            host_key("https://example.com/a").as_deref(),
            Some("example.com:443")
        );
        assert_eq!(
            host_key("https://127.0.0.1:8443/").as_deref(),
            Some("127.0.0.1:8443")
        );
    }
}
