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

use objc2::encode::{Encoding, RefEncode};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{MainThreadOnly, Message, msg_send};
use objc2_app_kit::{NSAlert, NSAlertSecondButtonReturn, NSAlertStyle};
use objc2_foundation::{
    NSArray, NSData, NSError, NSInteger, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLCredential, NSURLErrorServerCertificateHasBadDate,
    NSURLErrorServerCertificateHasUnknownRoot, NSURLErrorServerCertificateNotYetValid,
    NSURLErrorServerCertificateUntrusted,
};
use objc2_web_kit::{WKNavigationAction, WKNavigationType, WKWebView, WKWebsiteDataStore};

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

/// Certificate error currently shown in a web view.
struct PendingError {
    url: String,
    /// `host:port`
    host: String,
    /// DER
    certificate: Vec<u8>,
}

thread_local! {
    /// Keyed by web view address.
    static PENDING: RefCell<HashMap<usize, PendingError>> = RefCell::new(HashMap::new());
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

#[derive(Clone, Copy, PartialEq, Eq)]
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

fn current_url(web_view: &WKWebView) -> Option<String> {
    web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map(|s| s.to_string())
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
    PENDING.with(|pending| {
        pending.borrow_mut().insert(
            web_view_key(web_view),
            PendingError {
                url,
                host,
                certificate,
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

/// Handles "show anyway": adds the certificate exception and loads the original page.
/// Accepts only main-frame link clicks in the web view showing the error page.
pub(crate) fn proceed(web_view: &WKWebView, action: &WKNavigationAction) {
    let clicked = action.navigation_type() == WKNavigationType::LinkActivated
        // SAFETY: Reads targetFrame and calls isMainFrame on the WKFrameInfo that responds to it.
        && unsafe { action.targetFrame() }.is_some_and(|frame| unsafe {
            forwarding_target(&*frame, objc2::sel!(isMainFrame)).isMainFrame()
        });
    if !clicked {
        return;
    }
    let key = web_view_key(web_view);
    let Some(pending) = PENDING.with(|pending| pending.borrow_mut().remove(&key)) else {
        return;
    };
    // The error page is loaded under the original page's URL.
    if current_url(web_view).as_deref() != Some(pending.url.as_str()) {
        return;
    }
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
    if url.starts_with("http://") {
        return State::NotEncrypted;
    }
    if !url.starts_with("https://") {
        return State::None;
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

/// Lock icon for the address bar: SF Symbol name and accessibility description.
pub(crate) fn symbol(state: State) -> Option<(&'static str, String)> {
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
    pub(crate) fn present_security_info(&self, web_view: &WKWebView) {
        let state = state(web_view);
        let host = current_url(web_view)
            .and_then(|url| url::Url::parse(&url).ok()?.host_str().map(str::to_owned))
            .unwrap_or_default();
        let (title, message) = match state {
            State::None => return,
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
        };
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(&title));
        alert.setInformativeText(&NSString::from_str(&message));
        let ok = alert.addButtonWithTitle(&NSString::from_str(&tr!("privacy-ok")));
        let escape = crate::ui::close_on_escape(&alert, &ok);
        if let Some(controls) = self.site_permission_controls(web_view) {
            alert.setAccessoryView(Some(&controls));
        }
        // SAFETY: WKWebView's serverTrust returns an unowned SecTrustRef, or NULL.
        let trust: *const OpaqueSecTrust = unsafe { msg_send![web_view, serverTrust] };
        let can_show_certificate = state != State::NotEncrypted && !trust.is_null();
        if can_show_certificate {
            alert.addButtonWithTitle(&NSString::from_str(&tr!("privacy-show-certificate")));
        }
        let this = self.retain();
        let web_view = web_view.retain();
        self.present_alert_sheet(&alert, move |response| {
            let _ = &escape;
            if can_show_certificate && response == NSAlertSecondButtonReturn {
                this.show_certificate(&web_view);
            }
        });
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
