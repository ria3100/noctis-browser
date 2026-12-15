// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 接続の安全性。証明書エラーのページ、利用者が認めた証明書の例外、アドレスバーの鍵アイコンと証明書の表示。
//!
//! 例外は「そのホストの、そのとき見せた証明書」だけを認め、アプリを終了すると消える。

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{MainThreadOnly, Message, msg_send};
use objc2_app_kit::{NSAlert, NSAlertSecondButtonReturn, NSAlertStyle};
use objc2_foundation::{
    NSArray, NSData, NSError, NSInteger, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLCredential, NSURLErrorServerCertificateHasBadDate,
    NSURLErrorServerCertificateHasUnknownRoot, NSURLErrorServerCertificateNotYetValid,
    NSURLErrorServerCertificateUntrusted,
};
use objc2_web_kit::{WKNavigationAction, WKNavigationType, WKWebView};

use crate::prompts::forwarding_target;
use crate::window::WindowController;

/// 証明書エラーのページの「それでも表示する」のリンク先（ページからは開けず、noctis が受け取る）
pub(crate) const PROCEED_SCHEME: &str = "noctis-proceed-insecure";

/// Security.framework の SecTrustRef の中身（型の確認に使う）
#[repr(C)]
struct OpaqueSecTrust {
    _private: [u8; 0],
}

// SAFETY: Security.framework の宣言（typedef struct __SecTrust *SecTrustRef）と同じエンコーディング
unsafe impl RefEncode for OpaqueSecTrust {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__SecTrust", &[]));
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    /// 証明書の連鎖（CFArray、所有権付き）
    fn SecTrustCopyCertificateChain(trust: *const OpaqueSecTrust) -> *mut NSArray<AnyObject>;
    /// 証明書の DER（CFData、所有権付き）
    fn SecCertificateCopyData(certificate: *const AnyObject) -> *mut NSData;
}

// SFCertificatePanel（証明書を表示するシート）のため
#[link(name = "SecurityInterface", kind = "framework")]
unsafe extern "C" {}

/// 証明書エラーのページを出している Web ビューの、エラーの内容
struct PendingError {
    /// 開こうとしたページ
    url: String,
    /// `host:port`
    host: String,
    /// サーバーの証明書（DER）
    certificate: Vec<u8>,
}

thread_local! {
    /// Web ビュー（のアドレス）ごとの、表示中の証明書エラー
    static PENDING: RefCell<HashMap<usize, PendingError>> = RefCell::new(HashMap::new());
    /// 利用者が認めた証明書（`host:port` → DER）
    static EXCEPTIONS: RefCell<HashMap<String, Vec<u8>>> = RefCell::new(HashMap::new());
}

/// 表示中のページの接続の安全性
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// Web サイトではない（新しいタブ、ファイルなど）
    None,
    /// HTTPS で、ページの全体が暗号化されている
    Secure,
    /// 暗号化されていない（HTTP）
    NotEncrypted,
    /// HTTPS だが、ページの一部が暗号化されずに読み込まれている
    MixedContent,
    /// 証明書を確認できなかった（エラーのページ、または利用者が認めて表示中）
    CertificateError,
}

/// `url` の `host:port`（既定のポートも付ける）
fn host_key(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    Some(format!(
        "{}:{}",
        url.host_str()?,
        url.port_or_known_default()?
    ))
}

fn web_view_key(web_view: &WKWebView) -> usize {
    std::ptr::from_ref::<WKWebView>(web_view) as usize
}

fn current_url(web_view: &WKWebView) -> Option<String> {
    // SAFETY: WKWebView の URL は引数のない getter
    unsafe { web_view.URL() }
        .and_then(|u| u.absoluteString())
        .map(|s| s.to_string())
}

/// サーバーの証明書（連鎖の先頭）の DER
fn leaf_certificate(trust: *const OpaqueSecTrust) -> Option<Vec<u8>> {
    if trust.is_null() {
        return None;
    }
    // SAFETY: 所有権付きの CFArray / CFData を受け取る（NSArray / NSData と同じオブジェクト）
    let chain = unsafe { Retained::from_raw(SecTrustCopyCertificateChain(trust)) }?;
    let leaf = chain.firstObject()?;
    // SAFETY: 所有権付きの CFData を受け取る（NSData と同じオブジェクト）。leaf は連鎖の中の有効な証明書
    let data = unsafe { Retained::from_raw(SecCertificateCopyData(&raw const *leaf)) }?;
    Some(data.to_vec())
}

/// 利用者が表示を選べる証明書のエラーと、エラーページに出す理由
const CERTIFICATE_ERRORS: [(NSInteger, &str); 4] = [
    (
        NSURLErrorServerCertificateHasBadDate,
        "証明書の有効期限が切れています。",
    ),
    (
        NSURLErrorServerCertificateUntrusted,
        "証明書を信頼できません（自己署名の証明書や、別のサイトの証明書など）。",
    ),
    (
        NSURLErrorServerCertificateHasUnknownRoot,
        "証明書の発行元を信頼できません。",
    ),
    (
        NSURLErrorServerCertificateNotYetValid,
        "証明書がまだ有効になっていません。",
    ),
];

/// 読み込みのエラーが証明書のエラーなら、そのページの HTML（利用者が表示を選べるものだけ）
pub(crate) fn certificate_error_page(web_view: &WKWebView, error: &NSError) -> Option<String> {
    let reason = CERTIFICATE_ERRORS
        .iter()
        .find_map(|(code, reason)| (*code == error.code()).then_some(*reason))?;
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
    Some(noctis_core::page::certificate_error_page(
        &display_host,
        reason,
        &format!("{PROCEED_SCHEME}:"),
    ))
}

/// 閉じる Web ビューの、表示中の証明書エラーを忘れる
pub(crate) fn forget(web_view: &WKWebView) {
    PENDING.with(|pending| pending.borrow_mut().remove(&web_view_key(web_view)));
}

/// エラーのページの「それでも表示する」が押された。証明書を例外に加えて、開こうとしたページを開く。
/// エラーのページを出している Web ビューの、メインフレームのリンクのクリックだけを受け付ける
pub(crate) fn proceed(web_view: &WKWebView, action: &WKNavigationAction) {
    // SAFETY: WebKit が渡した有効な WKNavigationAction の getter を読むだけ
    let clicked = unsafe { action.navigationType() } == WKNavigationType::LinkActivated
        // SAFETY: targetFrame の getter を読み、isMainFrame に応答する実体（WKFrameInfo）で呼ぶ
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
    // エラーのページは開こうとしたページの URL で読み込んでいる
    if current_url(web_view).as_deref() != Some(pending.url.as_str()) {
        return;
    }
    EXCEPTIONS.with(|exceptions| {
        exceptions
            .borrow_mut()
            .insert(pending.host.clone(), pending.certificate)
    });
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&pending.url)) {
        // SAFETY: 有効な NSURLRequest を読み込むだけ
        unsafe { web_view.loadRequest(&objc2_foundation::NSURLRequest::requestWithURL(&url)) };
    }
}

/// 利用者が認めた証明書なら、それで接続を続けるための資格情報
pub(crate) fn server_trust_credential(
    challenge: &NSURLAuthenticationChallenge,
) -> Option<Retained<NSURLCredential>> {
    let challenge = forwarding_target(challenge, objc2::sel!(protectionSpace));
    let space = challenge.protectionSpace();
    let space = forwarding_target(&*space, objc2::sel!(host));
    let method = space.authenticationMethod();
    // SAFETY: Foundation が定義する定数を読むだけ
    if !method.isEqualToString(unsafe { objc2_foundation::NSURLAuthenticationMethodServerTrust }) {
        return None;
    }
    let host = format!("{}:{}", space.host(), space.port());
    let expected = EXCEPTIONS.with(|exceptions| exceptions.borrow().get(&host).cloned())?;
    // SAFETY: NSURLProtectionSpace の serverTrust は SecTrustRef（所有権を移さない）を返す
    let trust: *const OpaqueSecTrust = unsafe { msg_send![&*space, serverTrust] };
    if leaf_certificate(trust)? != expected {
        return None;
    }
    let class = AnyClass::get(c"NSURLCredential")?;
    // SAFETY: trust は上で証明書を取り出せた有効な SecTrustRef。credentialForTrust: は NSURLCredential を返す
    unsafe { msg_send![class, credentialForTrust: trust] }
}

/// 表示中のページの接続の安全性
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
    if host_key(&url).is_some_and(|host| EXCEPTIONS.with(|e| e.borrow().contains_key(&host))) {
        return State::CertificateError;
    }
    // SAFETY: WKWebView の hasOnlySecureContent は引数のない getter
    if unsafe { web_view.hasOnlySecureContent() } {
        State::Secure
    } else {
        State::MixedContent
    }
}

/// アドレスバーの鍵のアイコン（SF Symbols の名前と説明）
pub(crate) fn symbol(state: State) -> Option<(&'static str, &'static str)> {
    match state {
        State::None => None,
        State::Secure => Some(("lock.fill", "安全な接続")),
        State::NotEncrypted | State::MixedContent | State::CertificateError => {
            Some(("exclamationmark.triangle.fill", "安全ではない接続"))
        }
    }
}

impl WindowController {
    /// アドレスバーの鍵のアイコンが押された。接続の安全性を説明し、HTTPS なら証明書を見られるようにする
    pub(crate) fn present_security_info(&self, web_view: &WKWebView) {
        let state = state(web_view);
        let host = current_url(web_view)
            .and_then(|url| url::Url::parse(&url).ok()?.host_str().map(str::to_owned))
            .unwrap_or_default();
        let (title, message) = match state {
            State::None => return,
            State::Secure => (
                format!("「{host}」への接続は安全です"),
                "この Web サイトとの通信は暗号化されていて、証明書も確認できています。",
            ),
            State::NotEncrypted => (
                format!("「{host}」への接続は安全ではありません"),
                "この Web サイトとの通信は暗号化されていません。パスワードやクレジットカード番号などを入力しないでください。",
            ),
            State::MixedContent => (
                format!("「{host}」への接続は完全には安全ではありません"),
                "このページの一部は暗号化されずに読み込まれています。",
            ),
            State::CertificateError => (
                format!("「{host}」への接続は安全ではありません"),
                "この Web サイトの証明書を確認できませんでした。",
            ),
        };
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(&title));
        alert.setInformativeText(&NSString::from_str(message));
        alert.addButtonWithTitle(&NSString::from_str("OK"));
        // SAFETY: WKWebView の serverTrust は SecTrustRef（所有権を移さない。なければ NULL）を返す
        let trust: *const OpaqueSecTrust = unsafe { msg_send![web_view, serverTrust] };
        let can_show_certificate = state != State::NotEncrypted && !trust.is_null();
        if can_show_certificate {
            alert.addButtonWithTitle(&NSString::from_str("証明書を表示"));
        }
        let this = self.retain();
        let web_view = web_view.retain();
        self.present_alert_sheet(&alert, move |response| {
            if can_show_certificate && response == NSAlertSecondButtonReturn {
                this.show_certificate(&web_view);
            }
        });
    }

    /// 表示中のページの証明書をシートで表示する（SecurityInterface の SFCertificatePanel）
    fn show_certificate(&self, web_view: &WKWebView) {
        let Some(window) = self.window() else {
            return;
        };
        // SAFETY: WKWebView の serverTrust は SecTrustRef（所有権を移さない。なければ NULL）を返す
        let trust: *const OpaqueSecTrust = unsafe { msg_send![web_view, serverTrust] };
        let Some(class) = AnyClass::get(c"SFCertificatePanel") else {
            return;
        };
        if trust.is_null() {
            return;
        }
        // SAFETY: SFCertificatePanel のクラスがあることは確認済みで、trust は NULL でない。引数の型は
        // SecurityInterface の宣言（delegate と didEndSelector はなし、contextInfo は NULL）に合わせている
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
