// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! WKWebView の設定と、WebKit の非公開 API を含む Web ビューまわりの小さな処理。

use crate::cocoa::{NavigationActionExt, WebViewExt};
use objc2::runtime::Sel;
use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, MainThreadMarker, Message, msg_send, sel};
use objc2_app_kit::NSEventModifierFlags;
use objc2_foundation::{
    NSBundle, NSError, NSNumber, NSObjectNSKeyValueCoding, NSString, NSURL, NSURLErrorCancelled,
    NSURLRequest, NSURLResponse, NSUUID,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationType, WKPermissionDecision, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore,
};
use url::Url;

use crate::security;
use crate::window::Activation;

thread_local! {
    /// スペースごとの Web ビューの設定（Cookie などの保存先を含む。全ウィンドウで共有する）
    static CONFIGURATIONS: RefCell<HashMap<String, Retained<WKWebViewConfiguration>>> =
        RefCell::new(HashMap::new());
}

/// スペースの Web ビューの設定（全ウィンドウで共有する）
pub(crate) fn space_configuration(
    mtm: MainThreadMarker,
    space: &str,
) -> Retained<WKWebViewConfiguration> {
    CONFIGURATIONS.with(|configurations| {
        configurations
            .borrow_mut()
            .entry(space.to_owned())
            .or_insert_with(|| {
                let store = space_data_store(mtm, space);
                let configuration = make_configuration(mtm, &store);
                crate::extensions::attach(mtm, &configuration, space, &store);
                configuration
            })
            .clone()
    })
}

/// スペースの設定を捨てる（スペースを消すとき。データストアを消す前に呼ぶ）
pub(crate) fn forget_space_configuration(space: &str) {
    CONFIGURATIONS.with(|configurations| configurations.borrow_mut().remove(space));
}

/// スペースのサイトのデータの保存先（データストアの ID）。Personal は既定のデータストアなので None
pub(crate) fn space_store_id(space: &str) -> Option<Retained<NSUUID>> {
    if space == crate::space::PERSONAL_ID {
        return None;
    }
    NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(space))
}

/// スペースのデータストア。Personal は既定のデータストア（スペースを入れる前のデータ）。
/// 一時プロファイルでは保存しないデータストアにする
pub(crate) fn space_data_store(mtm: MainThreadMarker, space: &str) -> Retained<WKWebsiteDataStore> {
    // SAFETY: メインスレッドでデータストアを作る・引くだけ
    let store = unsafe {
        if crate::profile::is_temporary() {
            WKWebsiteDataStore::nonPersistentDataStore(mtm)
        } else {
            match space_store_id(space) {
                Some(id) => WKWebsiteDataStore::dataStoreForIdentifier(&id, mtm),
                None => WKWebsiteDataStore::defaultDataStore(mtm),
            }
        }
    };
    crate::notifications::attach_data_store(&store, space);
    store
}

/// プライベートウィンドウの Web ビューの設定（Cookie などを保存しない）
pub(crate) fn private_configuration(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    // SAFETY: 保存しないデータストアを作るだけ
    let store = unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) };
    let configuration = make_configuration(mtm, &store);
    crate::extensions::attach(mtm, &configuration, crate::extensions::PRIVATE_KEY, &store);
    configuration
}

/// Web ビューの設定。サイトのデータは `store` に保存する
fn make_configuration(
    mtm: MainThreadMarker,
    store: &WKWebsiteDataStore,
) -> Retained<WKWebViewConfiguration> {
    // SAFETY: メインスレッドで作ったばかりの設定に値を入れるだけ。非公開の設定項目は
    // setValue:forKey: で NSNumber（BOOL）を入れる（WKPreferences が持つキー）
    unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setWebsiteDataStore(store);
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
        crate::window::passwords::install_password_watch(mtm, &configuration);
        crate::window::favicon::install_favicon_watch(mtm, &configuration);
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
        web_view.load_request(&request);
    }
}

/// タブバーに出す名前。
pub(crate) fn tab_label(web_view: &WKWebView) -> String {
    if let Some(title) = web_view.page_title().map(|t| t.to_string())
        && !title.is_empty()
    {
        return title;
    }
    web_view
        .url()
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

/// エージェントが裏で操作する Web ビューの扱いを切り替える（非公開 API）。
///
/// - `_setWindowOcclusionDetectionEnabled:` を切ると、ウィンドウがほかのウィンドウに隠れても処理を絞られない
/// - `_setShouldSuppressFirstResponderChanges:` を入れると、ページの中でフォーカスが動いても、
///   ウィンドウの入力の対象（ユーザーが入力中の欄）を奪わない
///
/// 使えない OS では何もしない（操作はできるが、隠れている間は遅くなり、入力の対象が移ることがある）。
pub(crate) fn set_agent_operating(web_view: &WKWebView, operating: bool) {
    // SAFETY: respondsToSelector で確かめてから、BOOL を 1 つ取るメソッドを呼ぶ
    unsafe {
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setWindowOcclusionDetectionEnabled:)];
        if responds {
            let _: () = msg_send![web_view, _setWindowOcclusionDetectionEnabled: !operating];
        }
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setShouldSuppressFirstResponderChanges:)];
        if responds {
            let _: () = msg_send![web_view, _setShouldSuppressFirstResponderChanges: operating];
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

/// タブの Web インスペクタ（非公開の WKInspector。`_inspector`）。使えなければ None
fn inspector_of(web_view: &WKWebView) -> Option<Retained<AnyObject>> {
    // SAFETY: respondsToSelector で確かめてから呼ぶ。_inspector は WKInspector（なければ nil）を返す
    unsafe {
        let responds: bool = msg_send![web_view, respondsToSelector: sel!(_inspector)];
        if !responds {
            return None;
        }
        let inspector: *mut AnyObject = msg_send![web_view, _inspector];
        Retained::retain(inspector)
    }
}

/// Web インスペクタの画面（WKWebView）を、窓を出さずにつないで返す（非公開の `inspectorWebView`）。
/// エージェントの開発者向けツールが、インスペクタのプロトコルを送るのに使う。使えなければ None
pub(crate) fn connect_inspector_frontend(web_view: &WKWebView) -> Option<Retained<WKWebView>> {
    let inspector = inspector_of(web_view)?;
    // SAFETY: respondsToSelector で確かめてから呼ぶ。connect は窓を出さずにインスペクタをつなぎ（引数も戻り値もない）、
    // inspectorWebView はインスペクタの画面の WKWebView を返す
    let frontend = unsafe {
        let responds: bool = msg_send![&*inspector, respondsToSelector: sel!(connect)];
        if !responds {
            return None;
        }
        let _: () = msg_send![&*inspector, connect];
        let responds: bool = msg_send![&*inspector, respondsToSelector: sel!(inspectorWebView)];
        if !responds {
            return None;
        }
        let frontend: *mut AnyObject = msg_send![&*inspector, inspectorWebView];
        Retained::retain(frontend)?
    };
    let frontend = frontend.downcast::<WKWebView>().ok()?;
    // 窓のないインスペクタの画面は隠れたページとして扱われ、プロトコルの処理を動かすタイマーが絞られる。
    // 絞らない設定にする（非公開の設定項目。なければ何もしない）
    // SAFETY: インスペクタの画面の設定と、その WKPreferences を取り出すだけ
    let preferences = unsafe { frontend.configuration().preferences() };
    // SAFETY: respondsToSelector で確かめてから、BOOL を 1 つ受け取り何も返さない設定項目を呼ぶ
    unsafe {
        if msg_send![&*preferences, respondsToSelector: sel!(_setHiddenPageDOMTimerThrottlingEnabled:)]
        {
            let _: () = msg_send![&*preferences, _setHiddenPageDOMTimerThrottlingEnabled: false];
        }
        if msg_send![&*preferences, respondsToSelector: sel!(_setHiddenPageDOMTimerThrottlingAutoIncreases:)]
        {
            let _: () =
                msg_send![&*preferences, _setHiddenPageDOMTimerThrottlingAutoIncreases: false];
        }
        if msg_send![&*preferences, respondsToSelector: sel!(_setPageVisibilityBasedProcessSuppressionEnabled:)]
        {
            let _: () =
                msg_send![&*preferences, _setPageVisibilityBasedProcessSuppressionEnabled: false];
        }
    }
    Some(frontend)
}

/// Web インスペクタの窓を出していなければ、つないだインスペクタを閉じる（エージェントが使い終えたとき）
pub(crate) fn close_hidden_inspector(web_view: &WKWebView) {
    let Some(inspector) = inspector_of(web_view) else {
        return;
    };
    // SAFETY: respondsToSelector で確かめてから呼ぶ。isVisible は BOOL を返し、close は引数も戻り値もない
    unsafe {
        let responds: bool = msg_send![&*inspector, respondsToSelector: sel!(isVisible)];
        let visible: bool = responds && msg_send![&*inspector, isVisible];
        let closable: bool = msg_send![&*inspector, respondsToSelector: sel!(close)];
        if !visible && closable {
            let _: () = msg_send![&*inspector, close];
        }
    }
}

/// ページを縮小・拡大して表示する（非公開のメソッド `_setViewScale:`。レスポンシブデザインモードで、
/// 画面より大きい端末の大きさを縮めて見せるのに使う）。レイアウトの幅は、Web ビューの幅をこの倍率で割ったものになる
pub(crate) fn set_view_scale(web_view: &WKWebView, scale: f64) {
    // SAFETY: respondsToSelector で確かめてから呼ぶ。_setViewScale: は CGFloat を受け取り何も返さない
    unsafe {
        let responds: bool = msg_send![web_view, respondsToSelector: sel!(_setViewScale:)];
        if responds {
            let _: () = msg_send![web_view, _setViewScale: scale];
        }
    }
}

/// ページから見える画面の倍率（devicePixelRatio）を変える（非公開のメソッド `_setOverrideDeviceScaleFactor:`。
/// 0 なら上書きをやめる）
pub(crate) fn set_device_scale_override(web_view: &WKWebView, scale: f64) {
    // SAFETY: respondsToSelector で確かめてから呼ぶ。_setOverrideDeviceScaleFactor: は CGFloat を受け取り何も返さない
    unsafe {
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setOverrideDeviceScaleFactor:)];
        if responds {
            let _: () = msg_send![web_view, _setOverrideDeviceScaleFactor: scale];
        }
    }
}

/// ⌘ クリック・中クリックでリンクを開くとき、新しいタブを前面に出すか（⇧ も押していれば出す）。
/// それ以外の操作なら None
pub(crate) fn link_new_tab_disposition(action: &WKNavigationAction) -> Option<Activation> {
    if action.navigation_type() != WKNavigationType::LinkActivated {
        return None;
    }
    let flags = action.modifier_flags();
    // buttonNumber: 0 が左、1 が右、2 が中ボタン
    let middle = action.button_number() == 2;
    if !(flags.contains(NSEventModifierFlags::Command) || middle) {
        return None;
    }
    Some(if flags.contains(NSEventModifierFlags::Shift) {
        Activation::Foreground
    } else {
        Activation::Background
    })
}

/// ⇧ だけを押して左クリックしたリンク（プレビューで開く）か
pub(crate) fn is_peek_click(action: &WKNavigationAction) -> bool {
    let flags = action.modifier_flags();
    action.navigation_type() == WKNavigationType::LinkActivated
        && action.button_number() == 0
        && flags.contains(NSEventModifierFlags::Shift)
        && !flags.intersects(
            NSEventModifierFlags::Command
                | NSEventModifierFlags::Option
                | NSEventModifierFlags::Control,
        )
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
        return web_view.load_html(&html, failing_url.as_deref());
    }
    let html = noctis_core::page::error_page(&error.localizedDescription().to_string());
    web_view.load_html(&html, failing_url.as_deref())
}

/// WebKit のエラー `WebKitErrorFrameLoadInterruptedByPolicyChange`（WebKitErrors.h）。
/// 読み込みがダウンロードに切り替わったときに来る
const WEB_KIT_ERROR_FRAME_LOAD_INTERRUPTED_BY_POLICY_CHANGE: isize = 102;

/// メインフレームの、禁止されているポートへの移動なら、その URL とポート
pub(crate) fn blocked_port_of(action: &WKNavigationAction) -> Option<(Retained<NSURL>, u16)> {
    if !action.targets_main_frame() {
        return None;
    }
    let url = action.request_url()?;
    let parsed = Url::parse(&url.absoluteString()?.to_string()).ok()?;
    let port = noctis_core::page::blocked_port(&parsed)?;
    Some((url, port))
}
