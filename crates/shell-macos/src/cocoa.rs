//! objc2 が unsafe としている Apple の公開 API のうち、前提が型と AppKit / WebKit の約束で
//! 必ず成り立つものを、安全な関数にまとめる。
//!
//! objc2 は、任意のオブジェクト（`AnyObject`）や SEL を引数に取るメソッド、まだ安全か確かめていない
//! メソッドを一律に unsafe にしている。ここに置くのは、引数の型だけで前提が満たされるものに限る。
//! 前提を呼び出し側が守らなければならないもの（KVO の登録、delegate の設定、
//! `setInteractionState` など）はここに置かず、呼び出し側で unsafe のまま扱う。

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSButton, NSControl, NSEventModifierFlags, NSMenuItem, NSPasteboardType,
    NSPasteboardTypeString, NSTextField, NSToolbarItem, NSWindow,
};
use objc2_foundation::{NSError, NSString, NSURL, NSURLRequest, NSURLResponse};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationResponse, WKNavigationType, WKWebView,
};

/// 押されたときに target の action を呼ぶ部品（ボタン・メニュー項目・ツールバー項目など）
pub(crate) trait TargetAction {
    /// 押されたら `target` の `action` を呼ぶようにする。
    ///
    /// target は弱参照（AppKit のヘッダーで `weak`）なので、target が先に解放されても
    /// 宙に浮いたポインタは残らない。action は AppKit が `respondsToSelector:` で確かめてから
    /// `- (void)action:(id)sender` の形で送るので、どの SEL を渡しても未定義動作にはならない
    fn set_target_action(&self, target: &AnyObject, action: Sel);
}

impl TargetAction for NSControl {
    fn set_target_action(&self, target: &AnyObject, action: Sel) {
        // SAFETY: 上の説明のとおり、target は弱参照で、action は送る前に AppKit が確かめる
        unsafe {
            self.setTarget(Some(target));
            self.setAction(Some(action));
        }
    }
}

impl TargetAction for NSMenuItem {
    fn set_target_action(&self, target: &AnyObject, action: Sel) {
        // SAFETY: NSControl と同じ（NSMenuItem の target も weak）
        unsafe {
            self.setTarget(Some(target));
            self.setAction(Some(action));
        }
    }
}

impl TargetAction for NSToolbarItem {
    fn set_target_action(&self, target: &AnyObject, action: Sel) {
        // SAFETY: NSControl と同じ（NSToolbarItem の target も weak）
        unsafe {
            self.setTarget(Some(target));
            self.setAction(Some(action));
        }
    }
}

/// メニュー項目。target がなければ、action はファーストレスポンダから順に探される
pub(crate) fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    key: &str,
) -> Retained<NSMenuItem> {
    // SAFETY: action は送る前に AppKit が確かめる（TargetAction を参照）
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    }
}

/// メニュー項目に、action 側で読むオブジェクトを持たせる（項目が強参照で持つ）
pub(crate) fn set_represented_object(item: &NSMenuItem, object: &AnyObject) {
    // SAFETY: representedObject は項目が retain して持つだけで、AppKit は中身を使わない。
    // 読む側（action）が downcast で型を確かめる
    unsafe { item.setRepresentedObject(Some(object)) };
}

/// 文字のボタン
pub(crate) fn button(
    mtm: MainThreadMarker,
    title: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    // SAFETY: TargetAction と同じ（target は弱参照、action は送る前に確かめる）
    unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(action),
            mtm,
        )
    }
}

/// ラジオボタン
pub(crate) fn radio_button(
    mtm: MainThreadMarker,
    title: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    // SAFETY: TargetAction と同じ（target は弱参照、action は送る前に確かめる）
    unsafe {
        NSButton::radioButtonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(action),
            mtm,
        )
    }
}

/// 閉じても解放させない（Retained が持つので、AppKit に解放されると二重に解放してしまう）
pub(crate) fn keep_when_closed(window: &NSWindow) {
    // SAFETY: false にするのは常に安全（危ないのは true にして Retained と二重に解放すること）
    unsafe { window.setReleasedWhenClosed(false) };
}

/// 入力欄の文字をすべて選ぶ
pub(crate) fn select_all_text(field: &NSTextField) {
    // SAFETY: sender は使われず、nil でよい
    unsafe { field.selectText(None) };
}

/// クリップボードの文字列の種類
pub(crate) fn pasteboard_string_type() -> &'static NSPasteboardType {
    // SAFETY: AppKit が定義する、変わらない定数を読むだけ
    unsafe { NSPasteboardTypeString }
}

/// Web ビューの、引数の型だけで前提が満たされる操作
pub(crate) trait WebViewExt {
    /// 表示中のページの URL
    fn url(&self) -> Option<Retained<NSURL>>;
    /// 表示中のページの題名
    fn page_title(&self) -> Option<Retained<NSString>>;
    fn load_request(&self, request: &NSURLRequest) -> Option<Retained<WKNavigation>>;
    fn load_url(&self, url: &NSURL) -> Option<Retained<WKNavigation>>;
    /// HTML を表示する（`base` は相対 URL の基準と、アドレスバーに出す URL）
    fn load_html(&self, html: &str, base: Option<&NSURL>) -> Option<Retained<WKNavigation>>;
    fn reload_page(&self);
    fn go_back(&self);
    fn go_forward(&self);
    fn stop_loading(&self);
    fn is_loading(&self) -> bool;
    fn can_go_back(&self) -> bool;
    fn can_go_forward(&self) -> bool;
    fn page_zoom(&self) -> f64;
    fn set_page_zoom(&self, zoom: f64);
    /// 戻る・進むの履歴などの状態（セッションの保存用）
    fn interaction_state(&self) -> Option<Retained<AnyObject>>;
    /// ページで JavaScript を実行する。完了ハンドラは WebKit がメインスレッドで、
    /// 結果（または nil）とエラー（または nil）を渡して呼ぶ
    fn evaluate_script(
        &self,
        script: &str,
        completion: Option<&DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>,
    );
}

// SAFETY（以下の unsafe ブロックすべて）: WKWebView は MainThreadOnly なので、&self があれば
// メインスレッドにいる。どのメソッドも、引数は型どおりの値を渡すだけで、ほかに前提はない
impl WebViewExt for WKWebView {
    fn url(&self) -> Option<Retained<NSURL>> {
        // SAFETY: 引数のない getter
        unsafe { self.URL() }
    }
    fn page_title(&self) -> Option<Retained<NSString>> {
        // SAFETY: 引数のない getter
        unsafe { self.title() }
    }
    fn load_request(&self, request: &NSURLRequest) -> Option<Retained<WKNavigation>> {
        // SAFETY: 有効な NSURLRequest を渡すだけ
        unsafe { self.loadRequest(request) }
    }
    fn load_url(&self, url: &NSURL) -> Option<Retained<WKNavigation>> {
        self.load_request(&NSURLRequest::requestWithURL(url))
    }
    fn load_html(&self, html: &str, base: Option<&NSURL>) -> Option<Retained<WKNavigation>> {
        // SAFETY: HTML の文字列と、有効な NSURL（または nil）を渡すだけ
        unsafe { self.loadHTMLString_baseURL(&NSString::from_str(html), base) }
    }
    fn reload_page(&self) {
        // SAFETY: 引数のないメソッド
        unsafe { self.reload() };
    }
    fn go_back(&self) {
        // SAFETY: 引数のないメソッド（戻れないときは何もしない）
        unsafe { self.goBack() };
    }
    fn go_forward(&self) {
        // SAFETY: 引数のないメソッド（進めないときは何もしない）
        unsafe { self.goForward() };
    }
    fn stop_loading(&self) {
        // SAFETY: 引数のないメソッド
        unsafe { self.stopLoading() };
    }
    fn is_loading(&self) -> bool {
        // SAFETY: 引数のない getter
        unsafe { self.isLoading() }
    }
    fn can_go_back(&self) -> bool {
        // SAFETY: 引数のない getter
        unsafe { self.canGoBack() }
    }
    fn can_go_forward(&self) -> bool {
        // SAFETY: 引数のない getter
        unsafe { self.canGoForward() }
    }
    fn page_zoom(&self) -> f64 {
        // SAFETY: 引数のない getter
        unsafe { self.pageZoom() }
    }
    fn set_page_zoom(&self, zoom: f64) {
        // SAFETY: 倍率の数値を渡すだけ
        unsafe { self.setPageZoom(zoom) };
    }
    fn interaction_state(&self) -> Option<Retained<AnyObject>> {
        // SAFETY: 引数のない getter
        unsafe { self.interactionState() }
    }
    fn evaluate_script(
        &self,
        script: &str,
        completion: Option<&DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>,
    ) {
        // SAFETY: 文字列と、型の合った完了ハンドラ（または nil）を渡すだけ
        unsafe {
            self.evaluateJavaScript_completionHandler(&NSString::from_str(script), completion);
        }
    }
}

/// WebKit がデリゲートに渡す WKNavigationAction の getter
pub(crate) trait NavigationActionExt {
    fn navigation_type(&self) -> WKNavigationType;
    fn modifier_flags(&self) -> NSEventModifierFlags;
    /// 押されたボタン（0 が左、1 が右、2 が中ボタン）
    fn button_number(&self) -> isize;
    fn url_request(&self) -> Retained<NSURLRequest>;
    fn request_url(&self) -> Option<Retained<NSURL>>;
    /// メインフレームへの移動か
    fn targets_main_frame(&self) -> bool;
    fn should_perform_download(&self) -> bool;
}

// SAFETY（以下の unsafe ブロックすべて）: WKNavigationAction は MainThreadOnly で、
// どれも引数のない getter を読むだけ
impl NavigationActionExt for WKNavigationAction {
    fn navigation_type(&self) -> WKNavigationType {
        // SAFETY: 引数のない getter
        unsafe { self.navigationType() }
    }
    fn modifier_flags(&self) -> NSEventModifierFlags {
        // SAFETY: 引数のない getter
        unsafe { self.modifierFlags() }
    }
    fn button_number(&self) -> isize {
        // SAFETY: 引数のない getter
        unsafe { self.buttonNumber() }
    }
    fn url_request(&self) -> Retained<NSURLRequest> {
        // SAFETY: 引数のない getter
        unsafe { self.request() }
    }
    fn request_url(&self) -> Option<Retained<NSURL>> {
        self.url_request().URL()
    }
    fn targets_main_frame(&self) -> bool {
        // SAFETY: 引数のない getter（新しいウィンドウを開く移動では targetFrame は nil）
        unsafe { self.targetFrame() }.is_some_and(|frame| {
            // SAFETY: 引数のない getter
            unsafe { frame.isMainFrame() }
        })
    }
    fn should_perform_download(&self) -> bool {
        // SAFETY: 引数のない getter
        unsafe { self.shouldPerformDownload() }
    }
}

/// WebKit がデリゲートに渡す WKNavigationResponse の getter
pub(crate) trait NavigationResponseExt {
    fn is_for_main_frame(&self) -> bool;
    fn can_show_mime_type(&self) -> bool;
    fn url_response(&self) -> Retained<NSURLResponse>;
}

impl NavigationResponseExt for WKNavigationResponse {
    fn is_for_main_frame(&self) -> bool {
        // SAFETY: MainThreadOnly のオブジェクトの、引数のない getter
        unsafe { self.isForMainFrame() }
    }
    fn can_show_mime_type(&self) -> bool {
        // SAFETY: 同上
        unsafe { self.canShowMIMEType() }
    }
    fn url_response(&self) -> Retained<NSURLResponse> {
        // SAFETY: 同上
        unsafe { self.response() }
    }
}
