// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! WKWebView の設定と、WebKit の非公開 API を含む Web ビューまわりの小さな処理。

use objc2::runtime::Sel;
use std::cell::OnceCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, Message, msg_send, sel};
use objc2_app_kit::NSEventModifierFlags;
use objc2_foundation::{
    NSBundle, NSEdgeInsets, NSError, NSNumber, NSObjectNSKeyValueCoding, NSString, NSURL,
    NSURLErrorCancelled, NSURLRequest, NSURLResponse,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationType, WKPermissionDecision, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore,
};
use url::Url;

use crate::security;
use crate::window::{Activation, WindowKind};

thread_local! {
    /// 全ウィンドウで共有する Web ビューの設定（Cookie などの保存先を含む）
    pub(crate) static CONFIGURATION: OnceCell<Retained<WKWebViewConfiguration>> = const { OnceCell::new() };
}

/// 全ウィンドウで共有する Web ビューの設定
pub(crate) fn shared_configuration(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    CONFIGURATION.with(|c| {
        c.get_or_init(|| make_configuration(mtm, WindowKind::Normal))
            .clone()
    })
}

/// Web ビューの設定。プライベートウィンドウなら Cookie などを保存しない
pub(crate) fn make_configuration(
    mtm: MainThreadMarker,
    kind: WindowKind,
) -> Retained<WKWebViewConfiguration> {
    // SAFETY: メインスレッドで作ったばかりの設定に値を入れるだけ。非公開の設定項目は
    // setValue:forKey: で NSNumber（BOOL）を入れる（WKPreferences が持つキー）
    unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        // 一時プロファイルでも Cookie などを保存しない
        let store = if kind == WindowKind::Private || crate::profile::is_temporary() {
            WKWebsiteDataStore::nonPersistentDataStore(mtm)
        } else {
            WKWebsiteDataStore::defaultDataStore(mtm)
        };
        configuration.setWebsiteDataStore(&store);
        // Web インスペクタを開くのに必要（非公開の設定項目。show_inspector を参照）
        configuration.preferences().setValue_forKey(
            Some(&NSNumber::new_bool(true)),
            &NSString::from_str("developerExtrasEnabled"),
        );
        // getUserMedia（カメラ・マイク）を使えるようにする（非公開の設定項目。WKWebView では既定で無効）
        configuration.preferences().setValue_forKey(
            Some(&NSNumber::new_bool(true)),
            &NSString::from_str("mediaDevicesEnabled"),
        );
        // 動画などの全画面表示（Fullscreen API）。WKWebView では既定で無効
        configuration
            .preferences()
            .setElementFullscreenEnabled(true);
        // 既定の UA には Safari の識別子が付かず、簡易版のページを返すサイトがあるため付ける
        configuration.setApplicationNameForUserAgent(Some(&NSString::from_str(&format!(
            "Version/{} Safari/605.1.15",
            safari_version()
        ))));
        configuration
    }
}

/// インストールされている Safari のバージョン（UA に使う）。
pub(crate) fn safari_version() -> String {
    NSBundle::bundleWithPath(&NSString::from_str("/Applications/Safari.app"))
        .and_then(|bundle| {
            bundle.objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))
        })
        .and_then(|value| value.downcast::<NSString>().ok())
        .map_or_else(|| "18.0".to_owned(), |v| v.to_string())
}

pub(crate) fn load(web_view: &WKWebView, url: &Url) {
    if let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) {
        let request = NSURLRequest::requestWithURL(&ns_url);
        // SAFETY: 有効な NSURLRequest を読み込むだけ
        unsafe { web_view.loadRequest(&request) };
    }
}

/// タブバーに出す名前。
pub(crate) fn tab_label(web_view: &WKWebView) -> String {
    // SAFETY: WKWebView の title は引数のない getter
    if let Some(title) = unsafe { web_view.title() }.map(|t| t.to_string())
        && !title.is_empty()
    {
        return title;
    }
    // SAFETY: WKWebView の URL は引数のない getter
    unsafe { web_view.URL() }
        .and_then(|u| u.host())
        .map_or_else(|| "新しいタブ".to_owned(), |h| h.to_string())
}

/// `_WKMediaMutedState` の、音を消している状態
pub(crate) const MEDIA_AUDIO_MUTED: usize = 1 << 0;

/// ページの音が鳴っているか（非公開のプロパティ `_isPlayingAudio`）
/// `object` が `selector` のメソッドを持つか。
/// 非公開 API は OS の更新でなくなることがあり、ないものを呼ぶと例外で落ちるので、呼ぶ前に確かめる
pub(crate) fn responds_to<T: Message>(object: &T, selector: Sel) -> bool {
    // SAFETY: respondsToSelector: は NSObject のメソッドで、SEL を受け取り BOOL を返す
    unsafe { msg_send![object, respondsToSelector: selector] }
}

pub(crate) fn is_playing_audio(web_view: &WKWebView) -> bool {
    if !responds_to(web_view, sel!(_isPlayingAudio)) {
        return false;
    }
    // SAFETY: 確かめた非公開のプロパティ。BOOL を返す getter
    unsafe { msg_send![web_view, _isPlayingAudio] }
}

/// 非公開のミュートの状態（_WKMediaMutedState）。使えなければ None
fn media_muted_state(web_view: &WKWebView) -> Option<usize> {
    if !responds_to(web_view, sel!(_mediaMutedState))
        || !responds_to(web_view, sel!(_setPageMuted:))
    {
        return None;
    }
    // SAFETY: 確かめた非公開のプロパティ。_WKMediaMutedState（NSUInteger のビット）を返す getter
    Some(unsafe { msg_send![web_view, _mediaMutedState] })
}

/// ページの音を消しているか（非公開のプロパティ `_mediaMutedState`）
pub(crate) fn is_muted(web_view: &WKWebView) -> bool {
    media_muted_state(web_view).is_some_and(|state| state & MEDIA_AUDIO_MUTED != 0)
}

/// ページの音を消す / 出す（非公開のメソッド `_setPageMuted:`。カメラなどの状態は変えない）
pub(crate) fn set_muted(web_view: &WKWebView, muted: bool) {
    let Some(state) = media_muted_state(web_view) else {
        return;
    };
    let state = if muted {
        state | MEDIA_AUDIO_MUTED
    } else {
        state & !MEDIA_AUDIO_MUTED
    };
    // SAFETY: media_muted_state で確かめた非公開のメソッド。_WKMediaMutedState（NSUInteger のビット）を受け取り何も返さない
    unsafe {
        let _: () = msg_send![web_view, _setPageMuted: state];
    }
}

/// ページ上端の `top` pt がツールバーの下に隠れていることを WKWebView に伝える。
/// 先頭は隠れずに表示され、スクロールするとツールバーの下に潜る。
///
/// macOS 26 以降は公開 API、それより前は非公開 API（`_setObscuredInsets:`）を使う。
pub(crate) fn set_obscured_top_inset(web_view: &WKWebView, top: f64) {
    let insets = NSEdgeInsets {
        top,
        left: 0.0,
        bottom: 0.0,
        right: 0.0,
    };
    // SAFETY: respondsToSelector で確かめてから呼ぶ。_setObscuredInsets: は NSEdgeInsets を受け取る
    unsafe {
        let public: bool = msg_send![web_view, respondsToSelector: sel!(setObscuredContentInsets:)];
        if public {
            web_view.setObscuredContentInsets(insets);
            return;
        }
        let private: bool = msg_send![web_view, respondsToSelector: sel!(_setObscuredInsets:)];
        if private {
            let _: () = msg_send![web_view, _setObscuredInsets: insets];
        }
    }
}

/// Web インスペクタを noctis の中に開く（非公開 API `_inspector`）。
///
/// 非公開 API のため Mac App Store には出せず、OS の更新で使えなくなる可能性がある。
/// 使えない場合は何もしない（Safari の「開発」メニューからは引き続き検査できる）。
pub(crate) fn show_inspector(web_view: &WKWebView) {
    // SAFETY: respondsToSelector で確かめてから呼ぶ。_inspector は WKInspector（なければ nil）を返し、
    // show は引数も戻り値もない
    unsafe {
        let responds: bool = msg_send![web_view, respondsToSelector: sel!(_inspector)];
        if !responds {
            return;
        }
        let inspector: *mut AnyObject = msg_send![web_view, _inspector];
        let Some(inspector) = inspector.as_ref() else {
            return;
        };
        let responds: bool = msg_send![inspector, respondsToSelector: sel!(show)];
        if responds {
            let _: () = msg_send![inspector, show];
        }
    }
}

/// ⌘ クリック・中クリックでリンクを開くとき、新しいタブを前面に出すか（⇧ も押していれば出す）。
/// それ以外の操作なら None
pub(crate) fn link_new_tab_disposition(action: &WKNavigationAction) -> Option<Activation> {
    // SAFETY: WebKit が渡した有効な WKNavigationAction の getter を読むだけ
    if unsafe { action.navigationType() } != WKNavigationType::LinkActivated {
        return None;
    }
    // SAFETY: WebKit が渡した有効な WKNavigationAction の getter を読むだけ
    let flags = unsafe { action.modifierFlags() };
    // buttonNumber: 0 が左、1 が右、2 が中ボタン
    // SAFETY: WebKit が渡した有効な WKNavigationAction の getter を読むだけ
    let middle = unsafe { action.buttonNumber() } == 2;
    if !(flags.contains(NSEventModifierFlags::Command) || middle) {
        return None;
    }
    Some(if flags.contains(NSEventModifierFlags::Shift) {
        Activation::Foreground
    } else {
        Activation::Background
    })
}

pub(crate) fn permission_decision(granted: bool) -> WKPermissionDecision {
    if granted {
        WKPermissionDecision::Grant
    } else {
        WKPermissionDecision::Deny
    }
}

/// Content-Disposition: attachment で送られてきた（ダウンロードとして保存すべき）応答か
pub(crate) fn is_attachment(response: &NSURLResponse) -> bool {
    let Ok(http) = response
        .retain()
        .downcast::<objc2_foundation::NSHTTPURLResponse>()
    else {
        return false;
    };
    http.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition"))
        .is_some_and(|value| {
            value
                .to_string()
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("attachment")
        })
}

/// 禁止されているポートを開こうとしたときのエラーページを出す（URL は開こうとしたものにする）
pub(crate) fn show_blocked_port_page(
    web_view: &WKWebView,
    url: &NSURL,
    port: u16,
) -> Retained<WKNavigation> {
    let html = noctis_core::page::error_page(&noctis_core::page::blocked_port_description(port));
    // 基準の URL を禁止されているポートにすると、HTML の読み込みも止められる。
    // 応答を作って渡す読み込みなら通信はせず、アドレスバーには開こうとした URL が出る
    let request = NSURLRequest::requestWithURL(url);
    // SAFETY: メインスレッドで、有効な要求と HTML の文字列を渡すだけ
    unsafe {
        web_view.loadSimulatedRequest_responseHTMLString(&request, &NSString::from_str(&html))
    }
}

/// 読み込みに失敗したときの簡易エラーページ。エラーページを読み込んだらその読み込みを返す
pub(crate) fn show_error_page(
    web_view: &WKWebView,
    error: &NSError,
) -> Option<Retained<WKNavigation>> {
    // 利用者やページによる中断と、ダウンロードへの切り替えは除く
    let code = error.code();
    if code == NSURLErrorCancelled || code == WEB_KIT_ERROR_FRAME_LOAD_INTERRUPTED_BY_POLICY_CHANGE
    {
        return None;
    }
    let failing_url = error
        .userInfo()
        .objectForKey(&NSString::from_str("NSErrorFailingURLKey"))
        .and_then(|value| value.downcast::<NSURL>().ok());
    // 証明書のエラーは、理由と「それでも表示する」を出す
    if let Some(html) = security::certificate_error_page(web_view, error) {
        // SAFETY: HTML の文字列と基準の URL（なければ None）はどちらも有効な値
        return unsafe {
            web_view.loadHTMLString_baseURL(&NSString::from_str(&html), failing_url.as_deref())
        };
    }
    let html = noctis_core::page::error_page(&error.localizedDescription().to_string());
    // SAFETY: HTML の文字列と基準の URL（なければ None）はどちらも有効な値
    unsafe { web_view.loadHTMLString_baseURL(&NSString::from_str(&html), failing_url.as_deref()) }
}

/// WebKit のエラー `WebKitErrorFrameLoadInterruptedByPolicyChange`（WebKitErrors.h）。
/// 読み込みがダウンロードに切り替わったときに来る
const WEB_KIT_ERROR_FRAME_LOAD_INTERRUPTED_BY_POLICY_CHANGE: isize = 102;

/// メインフレームの、禁止されているポートへの移動なら、その URL とポート
pub(crate) fn blocked_port_of(action: &WKNavigationAction) -> Option<(Retained<NSURL>, u16)> {
    // SAFETY: WebKit がデリゲートに渡した有効な WKNavigationAction のプロパティを読むだけ
    let main_frame =
        unsafe { action.targetFrame() }.is_some_and(|frame| unsafe { frame.isMainFrame() });
    if !main_frame {
        return None;
    }
    // SAFETY: 同上
    let url = unsafe { action.request().URL() }?;
    let parsed = Url::parse(&url.absoluteString()?.to_string()).ok()?;
    let port = noctis_core::page::blocked_port(&parsed)?;
    Some((url, port))
}
