// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS の翻訳（端末の中で訳す）。Swift の橋渡し（swift/Translate.swift）を呼ぶ。

use std::ffi::{CStr, CString, c_char, c_void};

/// 翻訳できなかった理由
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslateError {
    /// 言語のデータがダウンロードされていない
    NotInstalled,
    /// この言語の組み合わせは翻訳できない
    Unsupported,
    /// 翻訳に失敗した（メッセージ付き）
    Failed(String),
}

type Done = Box<dyn FnOnce(Result<Vec<String>, TranslateError>)>;

type DoneCallback = extern "C" fn(*mut c_void, i32, *const *const c_char, usize, *const c_char);

unsafe extern "C" {
    fn noctis_translate(
        texts: *const *const c_char,
        count: usize,
        source: *const c_char,
        target: *const c_char,
        context: *mut c_void,
        done: DoneCallback,
    );
    fn noctis_detect_language(text: *const c_char) -> *mut c_char;
    fn noctis_preferred_language() -> *mut c_char;
    fn noctis_same_language(a: *const c_char, b: *const c_char) -> bool;
    fn noctis_language_name(code: *const c_char) -> *mut c_char;
    fn noctis_free_string(string: *mut c_char);
}

/// 文字列の NUL を取り除いて C の文字列にする
pub(crate) fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// 橋渡しが返した文字列を String にして解放する
fn take_string(pointer: *mut c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: 橋渡しが strdup で作った、NUL で終わる文字列。読んだあと 1 回だけ解放する
    let text = unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned();
    // SAFETY: 同上
    unsafe { noctis_free_string(pointer) };
    Some(text)
}

/// texts を source の言語から target の言語へ訳す。
/// 終わったら done をメインスレッドで呼ぶ（訳文は texts と同じ順）
pub fn translate(
    texts: &[String],
    source: &str,
    target: &str,
    done: impl FnOnce(Result<Vec<String>, TranslateError>) + 'static,
) {
    let strings: Vec<CString> = texts.iter().map(|t| c_string(t)).collect();
    let pointers: Vec<*const c_char> = strings.iter().map(|s| s.as_ptr()).collect();
    let (source, target) = (c_string(source), c_string(target));
    let context = Box::into_raw(Box::new(Box::new(done) as Done));
    // SAFETY: 文字列は呼び出しの間だけ使われる（橋渡しはすぐ複製する）。
    // context は finished で 1 回だけ取り戻す
    unsafe {
        noctis_translate(
            pointers.as_ptr(),
            pointers.len(),
            source.as_ptr(),
            target.as_ptr(),
            context.cast(),
            finished,
        );
    }
}

extern "C" fn finished(
    context: *mut c_void,
    status: i32,
    results: *const *const c_char,
    count: usize,
    message: *const c_char,
) {
    // SAFETY: translate で Box::into_raw した Done。橋渡しはこれを 1 回だけ呼ぶ
    let done = unsafe { Box::from_raw(context.cast::<Done>()) };
    let read = |pointer: *const c_char| {
        if pointer.is_null() {
            String::new()
        } else {
            // SAFETY: 橋渡しが渡す、呼び出しの間だけ有効な NUL で終わる文字列
            unsafe { CStr::from_ptr(pointer) }
                .to_string_lossy()
                .into_owned()
        }
    };
    let result = match status {
        0 => {
            let results = if results.is_null() {
                &[][..]
            } else {
                // SAFETY: 橋渡しが渡す count 個の文字列の配列（呼び出しの間だけ有効）
                unsafe { std::slice::from_raw_parts(results, count) }
            };
            Ok(results.iter().map(|&p| read(p)).collect())
        }
        1 => Err(TranslateError::NotInstalled),
        2 => Err(TranslateError::Unsupported),
        _ => Err(TranslateError::Failed(read(message))),
    };
    done(result);
}

/// 文章の言語（"en"、"zh-Hans" など）。分からなければ None
pub fn detect_language(text: &str) -> Option<String> {
    let text = c_string(text);
    // SAFETY: NUL で終わる文字列を渡し、返った文字列は take_string で解放する
    take_string(unsafe { noctis_detect_language(text.as_ptr()) })
}

/// 訳す先の言語（macOS の優先する言語）
pub fn preferred_language() -> String {
    // SAFETY: 引数なし。返った文字列は take_string で解放する
    take_string(unsafe { noctis_preferred_language() }).unwrap_or_else(|| "en".to_owned())
}

/// 2 つの言語が同じか（"ja" と "ja-JP" は同じ）
pub fn same_language(a: &str, b: &str) -> bool {
    let (a, b) = (c_string(a), c_string(b));
    // SAFETY: NUL で終わる文字列を 2 つ渡すだけ
    unsafe { noctis_same_language(a.as_ptr(), b.as_ptr()) }
}

/// 言語の名前（「英語」など）
pub fn language_name(code: &str) -> String {
    let c = c_string(code);
    // SAFETY: NUL で終わる文字列を渡し、返った文字列は take_string で解放する
    take_string(unsafe { noctis_language_name(c.as_ptr()) }).unwrap_or_else(|| code.to_owned())
}
