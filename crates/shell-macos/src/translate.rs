// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! On-device macOS translation via the Swift bridge (swift/Translate.swift).

use std::ffi::{CStr, CString, c_char, c_void};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslateError {
    /// Language data has not been downloaded.
    NotInstalled,
    Unsupported,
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

/// Strips NUL characters so the text can become a C string.
pub(crate) fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// Converts a string returned by the bridge into a `String` and frees it.
fn take_string(pointer: *mut c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: The bridge returns a NUL-terminated string from strdup; it is read, then freed exactly once.
    let text = unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned();
    // SAFETY: `pointer` came from the bridge and has not been freed yet.
    unsafe { noctis_free_string(pointer) };
    Some(text)
}

/// Translates `texts` from `source` to `target` and calls `done` on the main thread with results in the same order.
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
    // SAFETY: The strings only need to live for the call (the bridge copies them).
    // `context` is reclaimed exactly once in `finished`.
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
    // SAFETY: `context` is the `Done` boxed in `translate`; the bridge calls this exactly once.
    let done = unsafe { Box::from_raw(context.cast::<Done>()) };
    let read = |pointer: *const c_char| {
        if pointer.is_null() {
            String::new()
        } else {
            // SAFETY: The bridge passes a NUL-terminated string valid for the duration of the call.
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
                // SAFETY: The bridge passes an array of `count` strings valid for the duration of the call.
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

/// Detects the language of `text` ("en", "zh-Hans", ...).
pub fn detect_language(text: &str) -> Option<String> {
    let text = c_string(text);
    // SAFETY: Passes a NUL-terminated string; the result is freed by `take_string`.
    take_string(unsafe { noctis_detect_language(text.as_ptr()) })
}

/// Target language for translation: the user's preferred macOS language.
pub fn preferred_language() -> String {
    // SAFETY: No arguments; the result is freed by `take_string`.
    take_string(unsafe { noctis_preferred_language() }).unwrap_or_else(|| "en".to_owned())
}

/// Whether two codes name the same language ("ja" and "ja-JP" do).
pub fn same_language(a: &str, b: &str) -> bool {
    let (a, b) = (c_string(a), c_string(b));
    // SAFETY: Passes two NUL-terminated strings.
    unsafe { noctis_same_language(a.as_ptr(), b.as_ptr()) }
}

pub fn language_name(code: &str) -> String {
    let c = c_string(code);
    // SAFETY: Passes a NUL-terminated string; the result is freed by `take_string`.
    take_string(unsafe { noctis_language_name(c.as_ptr()) }).unwrap_or_else(|| code.to_owned())
}
