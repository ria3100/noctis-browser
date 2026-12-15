// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! WKWebView の設定と、WebKit の非公開 API を含む Web ビューまわりの小さな処理。

use std::cell::OnceCell;

use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::NSEventModifierFlags;
use objc2_foundation::{
    NSBundle, NSEdgeInsets, NSError, NSNumber, NSObjectNSKeyValueCoding, NSString, NSURL,
    NSURLRequest, NSURLResponse,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationType, WKPermissionDecision, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore,
};
use url::Url;

use crate::security;
use crate::window::WindowKind;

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
        .map(|v| v.to_string())
        .unwrap_or_else(|| "18.0".to_owned())
}

pub(crate) fn load(web_view: &WKWebView, url: &Url) {
    if let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) {
        let request = NSURLRequest::requestWithURL(&ns_url);
        unsafe { web_view.loadRequest(&request) };
    }
}

/// タブバーに出す名前。
pub(crate) fn tab_label(web_view: &WKWebView) -> String {
    if let Some(title) = unsafe { web_view.title() }.map(|t| t.to_string())
        && !title.is_empty()
    {
        return title;
    }
    unsafe { web_view.URL() }
        .and_then(|u| u.host())
        .map(|h| h.to_string())
        .unwrap_or_else(|| "新しいタブ".to_owned())
}

/// `_WKMediaMutedState` の、音を消している状態
pub(crate) const MEDIA_AUDIO_MUTED: usize = 1 << 0;

/// ページの音が鳴っているか（非公開のプロパティ `_isPlayingAudio`）
pub(crate) fn is_playing_audio(web_view: &WKWebView) -> bool {
    unsafe { msg_send![web_view, _isPlayingAudio] }
}

/// ページの音を消しているか（非公開のプロパティ `_mediaMutedState`）
pub(crate) fn is_muted(web_view: &WKWebView) -> bool {
    let state: usize = unsafe { msg_send![web_view, _mediaMutedState] };
    state & MEDIA_AUDIO_MUTED != 0
}

/// ページの音を消す / 出す（非公開のメソッド `_setPageMuted:`。カメラなどの状態は変えない）
pub(crate) fn set_muted(web_view: &WKWebView, muted: bool) {
    let state: usize = unsafe { msg_send![web_view, _mediaMutedState] };
    let state = if muted {
        state | MEDIA_AUDIO_MUTED
    } else {
        state & !MEDIA_AUDIO_MUTED
    };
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
pub(crate) fn link_new_tab_disposition(action: &WKNavigationAction) -> Option<bool> {
    if unsafe { action.navigationType() } != WKNavigationType::LinkActivated {
        return None;
    }
    let flags = unsafe { action.modifierFlags() };
    // buttonNumber: 0 が左、1 が右、2 が中ボタン
    let middle = unsafe { action.buttonNumber() } == 2;
    if !(flags.contains(NSEventModifierFlags::Command) || middle) {
        return None;
    }
    Some(flags.contains(NSEventModifierFlags::Shift))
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

/// 読み込みに失敗したときの簡易エラーページ。エラーページを読み込んだらその読み込みを返す
pub(crate) fn show_error_page(
    web_view: &WKWebView,
    error: &NSError,
) -> Option<Retained<WKNavigation>> {
    // 利用者やページによる中断（NSURLErrorCancelled）、ダウンロードへの切り替え（WebKitErrorFrameLoadInterruptedByPolicyChange）は除く
    let code = error.code();
    if code == -999 || code == 102 {
        return None;
    }
    let failing_url = error
        .userInfo()
        .objectForKey(&NSString::from_str("NSErrorFailingURLKey"))
        .and_then(|value| value.downcast::<NSURL>().ok());
    // 証明書のエラーは、理由と「それでも表示する」を出す
    if let Some(html) = security::certificate_error_page(web_view, error) {
        return unsafe {
            web_view.loadHTMLString_baseURL(&NSString::from_str(&html), failing_url.as_deref())
        };
    }
    let description = escape_html(&error.localizedDescription().to_string());
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>ページを開けません</title>\
         <style>body{{font:15px -apple-system,sans-serif;color:#555;max-width:560px;margin:15vh auto;padding:0 24px}}\
         h1{{font-size:22px;color:#222}}@media(prefers-color-scheme:dark){{body{{background:#1e1e1e;color:#aaa}}h1{{color:#eee}}}}</style>\
         <h1>ページを開けません</h1><p>{description}</p>"
    );
    unsafe { web_view.loadHTMLString_baseURL(&NSString::from_str(&html), failing_url.as_deref()) }
}

pub(crate) fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
