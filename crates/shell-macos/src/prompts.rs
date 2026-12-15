// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページからのダイアログ（alert / confirm / prompt / ファイル選択）をシートで表示する。
//!
//! WebKit から渡される完了ハンドラは必ず 1 回だけ呼ぶ（呼ばないとページが止まり、
//! 2 回呼ぶと WebKit が例外を投げる）。

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSSecureTextField, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation,
    NSView, NSWindow,
};
use objc2_foundation::{
    NSArray, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLAuthenticationMethodDefault, NSURLAuthenticationMethodHTTPBasic,
    NSURLAuthenticationMethodHTTPDigest, NSURLAuthenticationMethodNTLM, NSURLCredential,
    NSURLCredentialPersistence, NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{WKOpenPanelParameters, WKSecurityOrigin};

use crate::window::WindowController;

const ALERT_TITLE: &str = "このページからのメッセージ";
const OK: &str = "OK";
const CANCEL: &str = "キャンセル";

fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

impl WindowController {
    pub(crate) fn present_alert(&self, message: &NSString, done: RcBlock<dyn Fn()>) {
        self.alert_sheet(&message.to_string(), &[OK], None, move |_| done.call(()));
    }

    pub(crate) fn present_confirm(&self, message: &NSString, done: RcBlock<dyn Fn(Bool)>) {
        self.alert_sheet(&message.to_string(), &[OK, CANCEL], None, move |ok| {
            done.call((Bool::new(ok),))
        });
    }

    pub(crate) fn present_text_input(
        &self,
        prompt: &NSString,
        default_text: Option<&NSString>,
        done: RcBlock<dyn Fn(*mut NSString)>,
    ) {
        let field = NSTextField::textFieldWithString(
            default_text
                .map(|t| t.to_string())
                .as_deref()
                .map(ns)
                .as_deref()
                .unwrap_or(&ns("")),
            self.mtm(),
        );
        field.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(260.0, 24.0),
        ));
        let field_for_handler = field.clone();
        self.alert_sheet(
            &prompt.to_string(),
            &[OK, CANCEL],
            Some(&field),
            move |ok| {
                if ok {
                    let value = field_for_handler.stringValue();
                    done.call((Retained::as_ptr(&value).cast_mut(),));
                } else {
                    done.call((std::ptr::null_mut(),));
                }
            },
        );
    }

    pub(crate) fn present_open_panel(
        &self,
        parameters: &WKOpenPanelParameters,
        done: RcBlock<dyn Fn(*mut NSArray<NSURL>)>,
    ) {
        let Some(window) = self.ivars().window.get().cloned() else {
            done.call((std::ptr::null_mut(),));
            return;
        };
        let panel = NSOpenPanel::openPanel(self.mtm());
        unsafe {
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(parameters.allowsDirectories());
            panel.setAllowsMultipleSelection(parameters.allowsMultipleSelection());
        }
        let panel_for_handler = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response == NSModalResponseOK {
                let urls = panel_for_handler.URLs();
                done.call((Retained::as_ptr(&urls).cast_mut(),));
            } else {
                done.call((std::ptr::null_mut(),));
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&window, &handler);
    }

    /// ベーシック認証などのログイン。ユーザー名とパスワードを尋ね、キャンセルされたら
    /// 既定の処理（サーバーが返した 401 のページを表示する）にする。
    /// それ以外の認証（サーバー証明書の確認など）は WebKit の既定の処理に任せる。
    pub(crate) fn present_authentication(
        &self,
        challenge: &NSURLAuthenticationChallenge,
        done: RcBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
    ) {
        // WebKit が渡すのは中身を転送する代理のオブジェクト（WKObject）で、objc2 のデバッグ時の
        // メソッドの確認に通らないため、転送先の実体を使う
        let challenge = forwarding_target(challenge, objc2::sel!(protectionSpace));
        let space = challenge.protectionSpace();
        let space = forwarding_target(&*space, objc2::sel!(host));
        let method = space.authenticationMethod();
        // SAFETY: Foundation が定義する定数を読むだけ。
        let asks_password = unsafe {
            [
                NSURLAuthenticationMethodHTTPBasic,
                NSURLAuthenticationMethodHTTPDigest,
                NSURLAuthenticationMethodNTLM,
                NSURLAuthenticationMethodDefault,
            ]
        }
        .iter()
        .any(|m| method.isEqualToString(m));
        if !asks_password {
            done.call((
                NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                std::ptr::null_mut(),
            ));
            return;
        }

        let mtm = self.mtm();
        let user = NSTextField::textFieldWithString(
            &challenge
                .proposedCredential()
                .and_then(|c| c.user())
                .unwrap_or_else(|| ns("")),
            mtm,
        );
        user.setPlaceholderString(Some(&ns("ユーザー名")));
        let password: Retained<NSSecureTextField> = NSSecureTextField::new(mtm);
        password.setPlaceholderString(Some(&ns("パスワード")));
        for field in [&*user, &**password] {
            field
                .widthAnchor()
                .constraintEqualToConstant(260.0)
                .setActive(true);
        }
        let fields = NSStackView::stackViewWithViews(
            &NSArray::from_retained_slice(&[
                Retained::into_super(Retained::into_super(user.clone())),
                Retained::into_super(Retained::into_super(Retained::into_super(password.clone()))),
            ]),
            mtm,
        );
        fields.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        fields.setSpacing(8.0);
        fields.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(260.0, 56.0),
        ));

        let host = space.host().to_string();
        let mut message = match space.realm().map(|r| r.to_string()) {
            Some(realm) if !realm.is_empty() => format!("「{realm}」へのログインが必要です。"),
            _ => "ログインが必要です。".to_owned(),
        };
        if challenge.previousFailureCount() > 0 {
            message.push_str("\nユーザー名またはパスワードが正しくありません。");
        }
        if !space.receivesCredentialSecurely() {
            message.push_str(
                "\nこの接続は暗号化されていないため、パスワードが盗み見られるおそれがあります。",
            );
        }
        let user_for_handler = user.clone();
        let password_for_handler = password.clone();
        self.alert_sheet_titled(
            &format!("{host} にログイン"),
            &message,
            &["ログイン", CANCEL],
            Some(&fields),
            move |ok| {
                if ok {
                    let credential = NSURLCredential::credentialWithUser_password_persistence(
                        &user_for_handler.stringValue(),
                        &password_for_handler.stringValue(),
                        NSURLCredentialPersistence::ForSession,
                    );
                    done.call((
                        NSURLSessionAuthChallengeDisposition::UseCredential,
                        Retained::as_ptr(&credential).cast_mut(),
                    ));
                } else {
                    done.call((
                        NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                        std::ptr::null_mut(),
                    ));
                }
            },
        );
    }

    /// カメラ・マイク・位置情報などの使用の許可を尋ねる。`done(許可されたか)` を必ず 1 回呼ぶ
    pub(crate) fn present_permission(
        &self,
        origin: &WKSecurityOrigin,
        what: &str,
        done: impl Fn(bool) + 'static,
    ) {
        let origin = forwarding_target(origin, objc2::sel!(host));
        let host = unsafe { origin.host() }.to_string();
        let host = if host.is_empty() {
            "このページ".to_owned()
        } else {
            format!("「{host}」")
        };
        self.alert_sheet_titled(
            &format!("{host}が{what}の使用を求めています"),
            &format!("許可すると、このページで{what}が使われます。"),
            &["許可", "許可しない"],
            None,
            done,
        );
    }

    /// ページが通知を出す許可を求めたときのシート。`done(許可したか)` を呼ぶ
    pub(crate) fn present_notification_permission(
        &self,
        origin: &WKSecurityOrigin,
        done: impl Fn(bool) + 'static,
    ) {
        let origin = forwarding_target(origin, objc2::sel!(host));
        let host = unsafe { origin.host() }.to_string();
        self.alert_sheet_titled(
            &format!("「{host}」が通知の送信を求めています"),
            "許可すると、このサイトからの通知が macOS の通知として表示されます。",
            &["許可", "許可しない"],
            None,
            done,
        );
    }

    /// NSAlert をシートで表示し、閉じたら `on_close(最初のボタンが押されたか)` を呼ぶ。
    fn alert_sheet(
        &self,
        message: &str,
        buttons: &[&str],
        accessory: Option<&NSView>,
        on_close: impl Fn(bool) + 'static,
    ) {
        self.alert_sheet_titled(ALERT_TITLE, message, buttons, accessory, on_close);
    }

    /// 見出し付きの NSAlert をシートで表示する（alert_sheet を参照）。
    fn alert_sheet_titled(
        &self,
        title: &str,
        message: &str,
        buttons: &[&str],
        accessory: Option<&NSView>,
        on_close: impl Fn(bool) + 'static,
    ) {
        let Some(window) = self.ivars().window.get().cloned() else {
            on_close(false);
            return;
        };
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&ns(title));
        alert.setInformativeText(&ns(message));
        for (index, title) in buttons.iter().enumerate() {
            let button = alert.addButtonWithTitle(&ns(title));
            // 2 番目のボタン（キャンセル・許可しない）に esc を割り当てる
            // （英語以外の「キャンセル」には自動で割り当てられない）
            if index == 1 {
                button.setKeyEquivalent(&ns("\u{1b}"));
            }
        }
        if let Some(accessory) = accessory {
            alert.setAccessoryView(Some(accessory));
            alert.layout();
            alert.window().setInitialFirstResponder(Some(accessory));
        }

        let sheet: Retained<NSWindow> = alert.window();
        self.ivars().sheets.borrow_mut().push(sheet.clone());
        let this = self.retain();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            {
                let delegate = &this;
                delegate
                    .ivars()
                    .sheets
                    .borrow_mut()
                    .retain(|s| !std::ptr::eq(&**s, &*sheet));
            }
            on_close(response == NSAlertFirstButtonReturn);
        });
        alert.beginSheetModalForWindow_completionHandler(&window, Some(&handler));
    }
}

/// `object` が `probe` を自分では持たず、別のオブジェクトに転送している（WebKit の WKObject などの
/// 代理）なら、転送先の実体を返す。そうでなければ `object` 自身を返す。
pub(crate) fn forwarding_target<T: objc2::Message>(
    object: &T,
    probe: objc2::runtime::Sel,
) -> Retained<T> {
    let any: &objc2::runtime::AnyObject = unsafe { &*(object as *const T).cast() };
    if any.class().responds_to(probe) {
        return object.retain();
    }
    // forwardingTargetForSelector: も代理のクラスの一覧には出てこないことがあるので、
    // メソッドの確認をしない objc_msgSend で直接呼ぶ
    let send: unsafe extern "C-unwind" fn(
        *const objc2::runtime::AnyObject,
        objc2::runtime::Sel,
        objc2::runtime::Sel,
    ) -> *mut objc2::runtime::AnyObject =
        // SAFETY: objc_msgSend は呼び出す側が実際の引数と戻り値の型で呼ぶ関数
        unsafe { std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()) };
    // SAFETY: forwardingTargetForSelector: は SEL を受け取りオブジェクト（または nil）を返す
    let target = unsafe { send(any, objc2::sel!(forwardingTargetForSelector:), probe) };
    // 転送先が `probe` に応答しなければ、型が合わないものとして使わない
    // SAFETY: nil でなければ有効なオブジェクト
    let responds = unsafe { target.as_ref() }.is_some_and(|t| t.class().responds_to(probe));
    if !responds {
        return object.retain();
    }
    // SAFETY: 転送先は代理が中継している実体で、`probe` に応答する同じ種類のオブジェクト
    match unsafe { Retained::retain(target.cast::<T>()) } {
        Some(target) => target,
        None => object.retain(),
    }
}
