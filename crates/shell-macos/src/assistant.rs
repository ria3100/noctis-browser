// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 端末の中の言語モデル（Apple Intelligence）。Swift の橋渡し（swift/Assistant.swift）を呼ぶ。
//! 選んだ文字のそばに出す短い解説に使う（文章を外へ送らない）。

use std::ffi::{CStr, c_char, c_void};

use crate::translate::c_string;

/// 使えないときの理由
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    /// この Mac では使えない
    DeviceNotEligible,
    /// Apple Intelligence が切ってある
    NotEnabled,
    /// モデルの準備中（ダウンロード中など）
    NotReady,
    Other,
}

impl Unavailable {
    /// 利用者に見せる説明
    pub fn message(self) -> &'static str {
        match self {
            Self::DeviceNotEligible => "この Mac では Apple Intelligence を使えません。",
            Self::NotEnabled => {
                "Apple Intelligence が切ってあります。システム設定の「Apple Intelligence と Siri」で入れてください。"
            }
            Self::NotReady => "Apple Intelligence の準備中です。しばらくしてから試してください。",
            Self::Other => "Apple Intelligence を使えません。",
        }
    }
}

type Done = Box<dyn FnOnce(Result<String, String>)>;

type DoneCallback = extern "C" fn(*mut c_void, i32, *const c_char);

unsafe extern "C" {
    fn noctis_assistant_availability() -> i32;
    fn noctis_assistant_respond(
        instructions: *const c_char,
        prompt: *const c_char,
        context: *mut c_void,
        done: DoneCallback,
    );
}

/// 使えるか（使えなければ理由）
pub fn availability() -> Result<(), Unavailable> {
    // SAFETY: 引数なしで状態を返すだけ
    match unsafe { noctis_assistant_availability() } {
        0 => Ok(()),
        1 => Err(Unavailable::DeviceNotEligible),
        2 => Err(Unavailable::NotEnabled),
        3 => Err(Unavailable::NotReady),
        _ => Err(Unavailable::Other),
    }
}

/// instructions のもとで prompt に答える。終わったら done をメインスレッドで呼ぶ（失敗ならメッセージ）
pub fn respond(
    instructions: &str,
    prompt: &str,
    done: impl FnOnce(Result<String, String>) + 'static,
) {
    let (instructions, prompt) = (c_string(instructions), c_string(prompt));
    let context = Box::into_raw(Box::new(Box::new(done) as Done));
    // SAFETY: 文字列は呼び出しの間だけ使われる（橋渡しはすぐ複製する）。context は finished で 1 回だけ取り戻す
    unsafe {
        noctis_assistant_respond(
            instructions.as_ptr(),
            prompt.as_ptr(),
            context.cast(),
            finished,
        );
    }
}

extern "C" fn finished(context: *mut c_void, status: i32, text: *const c_char) {
    // SAFETY: respond で Box::into_raw した Done。橋渡しはこれを 1 回だけ呼ぶ
    let done = unsafe { Box::from_raw(context.cast::<Done>()) };
    let text = if text.is_null() {
        String::new()
    } else {
        // SAFETY: 橋渡しが渡す、呼び出しの間だけ有効な NUL で終わる文字列
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    };
    done(if status == 0 { Ok(text) } else { Err(text) });
}
