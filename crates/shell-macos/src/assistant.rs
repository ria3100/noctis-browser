// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! On-device language model (Apple Intelligence) via the Swift bridge (swift/Assistant.swift).
//! Used for short explanations next to selected text; text never leaves the device.

use std::ffi::{CStr, c_char, c_void};

use crate::translate::c_string;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    DeviceNotEligible,
    NotEnabled,
    /// The model is still being prepared (e.g. downloading).
    NotReady,
    Other,
}

impl Unavailable {
    /// User-facing explanation.
    pub fn message(self) -> String {
        match self {
            Self::DeviceNotEligible => tr!("agent-assistant-device-not-eligible"),
            Self::NotEnabled => tr!("agent-assistant-not-enabled"),
            Self::NotReady => tr!("agent-assistant-not-ready"),
            Self::Other => tr!("agent-assistant-unavailable"),
        }
    }
}

/// English name of the UI language, for telling a model which language to answer in.
pub(crate) fn output_language() -> &'static str {
    match crate::i18n::language() {
        "ja" => "Japanese",
        "zh-Hans" => "Simplified Chinese",
        "zh-Hant" => "Traditional Chinese",
        "ko" => "Korean",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "it" => "Italian",
        "pt-BR" => "Brazilian Portuguese",
        _ => "English",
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

pub fn availability() -> Result<(), Unavailable> {
    // SAFETY: Takes no arguments and only returns a status.
    match unsafe { noctis_assistant_availability() } {
        0 => Ok(()),
        1 => Err(Unavailable::DeviceNotEligible),
        2 => Err(Unavailable::NotEnabled),
        3 => Err(Unavailable::NotReady),
        _ => Err(Unavailable::Other),
    }
}

/// Answers `prompt` under `instructions`; calls `done` on the main thread (with a message on failure).
pub fn respond(
    instructions: &str,
    prompt: &str,
    done: impl FnOnce(Result<String, String>) + 'static,
) {
    let (instructions, prompt) = (c_string(instructions), c_string(prompt));
    let context = Box::into_raw(Box::new(Box::new(done) as Done));
    // SAFETY: The strings are only used during the call (the bridge copies them); `context` is reclaimed exactly once in `finished`.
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
    // SAFETY: `context` is the `Done` boxed via `Box::into_raw` in `respond`; the bridge calls this exactly once.
    let done = unsafe { Box::from_raw(context.cast::<Done>()) };
    let text = if text.is_null() {
        String::new()
    } else {
        // SAFETY: The bridge passes a NUL-terminated string valid for the duration of the call.
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    };
    done(if status == 0 { Ok(text) } else { Err(text) });
}
