// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイトごとの許可（通知・カメラ・マイク・位置情報）。ワークスペースごとに分けて保存する。
//!
//! NSUserDefaults の `SitePermissions.{ワークスペースの ID}` に `{ "種類 オリジン": 許可したか }` を保存する。
//! 一時プロファイルでは保存しない（起動している間だけ覚える）。プライベートウィンドウでは使わない。

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::sel;
use objc2_foundation::{NSMutableDictionary, NSNumber, NSString, NSUserDefaults};
use objc2_web_kit::WKSecurityOrigin;

use crate::prompts::forwarding_target;

/// 許可を保存する NSUserDefaults のキーの前半（後ろにワークスペースの ID を付ける）
const DEFAULTS_PREFIX: &str = "SitePermissions.";

/// ワークスペースを入れる前の、通知の許可のキー（Personal に移す）
const LEGACY_NOTIFICATIONS_KEY: &str = "NotificationPermissions";

/// 許可の種類
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Permission {
    Notifications,
    Camera,
    Microphone,
    Geolocation,
}

impl Permission {
    /// 保存に使う名前
    fn key(self) -> &'static str {
        match self {
            Self::Notifications => "notifications",
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::Geolocation => "geolocation",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        [
            Self::Notifications,
            Self::Camera,
            Self::Microphone,
            Self::Geolocation,
        ]
        .into_iter()
        .find(|p| p.key() == key)
    }
}

/// 1 つのワークスペースの許可
type Permissions = HashMap<(Permission, String), bool>;

thread_local! {
    /// ワークスペースの ID ごとの許可（最初に使うときに NSUserDefaults から読む）
    static CACHE: RefCell<HashMap<String, Permissions>> = RefCell::new(HashMap::new());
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

/// ワークスペースで、サイトに許可したか（まだ尋ねていなければ None）
pub(crate) fn get(workspace: &str, permission: Permission, origin: &str) -> Option<bool> {
    with_workspace(workspace, |permissions| {
        permissions.get(&(permission, origin.to_owned())).copied()
    })
}

/// ワークスペースで、サイトに許可したかを記録する
pub(crate) fn set(workspace: &str, permission: Permission, origin: &str, allowed: bool) {
    with_workspace(workspace, |permissions| {
        permissions.insert((permission, origin.to_owned()), allowed);
    });
    save(workspace);
}

/// ワークスペースで、種類ごとの許可の一覧（{ オリジン: 許可したか }）
pub(crate) fn list(workspace: &str, permission: Permission) -> Vec<(String, bool)> {
    with_workspace(workspace, |permissions| {
        permissions
            .iter()
            .filter(|((p, _), _)| *p == permission)
            .map(|((_, origin), allowed)| (origin.clone(), *allowed))
            .collect()
    })
}

/// ワークスペースの許可をすべて消す（ワークスペースを消すとき）
pub(crate) fn remove_workspace(workspace: &str) {
    CACHE.with(|cache| cache.borrow_mut().remove(workspace));
    if !crate::profile::is_temporary() {
        NSUserDefaults::standardUserDefaults().removeObjectForKey(&defaults_key(workspace));
    }
}

fn defaults_key(workspace: &str) -> objc2::rc::Retained<NSString> {
    NSString::from_str(&format!("{DEFAULTS_PREFIX}{workspace}"))
}

fn with_workspace<R>(workspace: &str, f: impl FnOnce(&mut Permissions) -> R) -> R {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let permissions = cache
            .entry(workspace.to_owned())
            .or_insert_with(|| load(workspace));
        f(permissions)
    })
}

fn load(workspace: &str) -> Permissions {
    let mut permissions = Permissions::new();
    if crate::profile::is_temporary() {
        return permissions;
    }
    let defaults = NSUserDefaults::standardUserDefaults();
    match defaults.dictionaryForKey(&defaults_key(workspace)) {
        Some(dictionary) => {
            for key in dictionary.allKeys() {
                let key = key.to_string();
                let Some((permission, origin)) = key
                    .split_once(' ')
                    .and_then(|(p, o)| Some((Permission::from_key(p)?, o.to_owned())))
                else {
                    continue;
                };
                if let Some(value) = dictionary
                    .objectForKey(&*NSString::from_str(&key))
                    .and_then(|v| v.downcast::<NSNumber>().ok())
                {
                    permissions.insert((permission, origin), value.boolValue());
                }
            }
        }
        // ワークスペースを入れる前の通知の許可は、Personal のものとして読む（次に保存したときに移る）
        None if workspace == crate::workspace::PERSONAL_ID => {
            if let Some(dictionary) =
                defaults.dictionaryForKey(&NSString::from_str(LEGACY_NOTIFICATIONS_KEY))
            {
                for origin in dictionary.allKeys() {
                    if let Some(value) = dictionary
                        .objectForKey(&origin)
                        .and_then(|v| v.downcast::<NSNumber>().ok())
                    {
                        permissions.insert(
                            (Permission::Notifications, origin.to_string()),
                            value.boolValue(),
                        );
                    }
                }
            }
        }
        None => {}
    }
    permissions
}

fn save(workspace: &str) {
    if crate::profile::is_temporary() {
        return;
    }
    let dictionary = NSMutableDictionary::<NSString, NSNumber>::new();
    with_workspace(workspace, |permissions| {
        for ((permission, origin), allowed) in permissions.iter() {
            dictionary.insert(
                &*NSString::from_str(&format!("{} {origin}", permission.key())),
                &*NSNumber::new_bool(*allowed),
            );
        }
    });
    // SAFETY: NSDictionary<NSString, NSNumber> はプロパティリストとして保存できる値
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&dictionary), &defaults_key(workspace));
    }
}
