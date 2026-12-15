// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! NSEvent のキー情報を UI Events（keyboard-types）の値に変換する。
//!
//! キーコードは macOS の仮想キーコード（Carbon の kVK_*）。

use noctis_engine::keyboard::{Code, Key, Location, Modifiers, NamedKey};
use objc2_app_kit::{NSEvent, NSEventModifierFlags};

/// 物理キーの位置。
pub fn code(key_code: u16) -> Code {
    use Code::*;
    match key_code {
        0x00 => KeyA,
        0x01 => KeyS,
        0x02 => KeyD,
        0x03 => KeyF,
        0x04 => KeyH,
        0x05 => KeyG,
        0x06 => KeyZ,
        0x07 => KeyX,
        0x08 => KeyC,
        0x09 => KeyV,
        0x0A => IntlBackslash,
        0x0B => KeyB,
        0x0C => KeyQ,
        0x0D => KeyW,
        0x0E => KeyE,
        0x0F => KeyR,
        0x10 => KeyY,
        0x11 => KeyT,
        0x12 => Digit1,
        0x13 => Digit2,
        0x14 => Digit3,
        0x15 => Digit4,
        0x16 => Digit6,
        0x17 => Digit5,
        0x18 => Equal,
        0x19 => Digit9,
        0x1A => Digit7,
        0x1B => Minus,
        0x1C => Digit8,
        0x1D => Digit0,
        0x1E => BracketRight,
        0x1F => KeyO,
        0x20 => KeyU,
        0x21 => BracketLeft,
        0x22 => KeyI,
        0x23 => KeyP,
        0x24 => Enter,
        0x25 => KeyL,
        0x26 => KeyJ,
        0x27 => Quote,
        0x28 => KeyK,
        0x29 => Semicolon,
        0x2A => Backslash,
        0x2B => Comma,
        0x2C => Slash,
        0x2D => KeyN,
        0x2E => KeyM,
        0x2F => Period,
        0x30 => Tab,
        0x31 => Space,
        0x32 => Backquote,
        0x33 => Backspace,
        0x35 => Escape,
        0x36 => MetaRight,
        0x37 => MetaLeft,
        0x38 => ShiftLeft,
        0x39 => CapsLock,
        0x3A => AltLeft,
        0x3B => ControlLeft,
        0x3C => ShiftRight,
        0x3D => AltRight,
        0x3E => ControlRight,
        0x3F => Fn,
        0x40 => F17,
        0x41 => NumpadDecimal,
        0x43 => NumpadMultiply,
        0x45 => NumpadAdd,
        0x47 => NumLock,
        0x48 => AudioVolumeUp,
        0x49 => AudioVolumeDown,
        0x4A => AudioVolumeMute,
        0x4B => NumpadDivide,
        0x4C => NumpadEnter,
        0x4E => NumpadSubtract,
        0x4F => F18,
        0x50 => F19,
        0x51 => NumpadEqual,
        0x52 => Numpad0,
        0x53 => Numpad1,
        0x54 => Numpad2,
        0x55 => Numpad3,
        0x56 => Numpad4,
        0x57 => Numpad5,
        0x58 => Numpad6,
        0x59 => Numpad7,
        0x5A => F20,
        0x5B => Numpad8,
        0x5C => Numpad9,
        0x5D => IntlYen,
        0x5E => IntlRo,
        0x5F => NumpadComma,
        0x60 => F5,
        0x61 => F6,
        0x62 => F7,
        0x63 => F3,
        0x64 => F8,
        0x65 => F9,
        0x66 => Lang2,
        0x67 => F11,
        0x68 => Lang1,
        0x69 => F13,
        0x6A => F16,
        0x6B => F14,
        0x6D => F10,
        0x6E => ContextMenu,
        0x6F => F12,
        0x71 => F15,
        0x72 => Help,
        0x73 => Home,
        0x74 => PageUp,
        0x75 => Delete,
        0x76 => F4,
        0x77 => End,
        0x78 => F2,
        0x79 => PageDown,
        0x7A => F1,
        0x7B => ArrowLeft,
        0x7C => ArrowRight,
        0x7D => ArrowDown,
        0x7E => ArrowUp,
        _ => Unidentified,
    }
}

/// 文字を生まないキー（矢印・機能キー・修飾キーなど）。
fn named_key(key_code: u16) -> Option<NamedKey> {
    use NamedKey::*;
    Some(match key_code {
        0x24 | 0x4C => Enter,
        0x30 => Tab,
        0x33 => Backspace,
        0x35 => Escape,
        0x36 | 0x37 => Meta,
        0x38 | 0x3C => Shift,
        0x39 => CapsLock,
        0x3A | 0x3D => Alt,
        0x3B | 0x3E => Control,
        0x3F => NamedKey::Fn,
        0x47 => Clear,
        0x48 => AudioVolumeUp,
        0x49 => AudioVolumeDown,
        0x4A => AudioVolumeMute,
        0x66 => Eisu,
        0x68 => KanaMode,
        0x6E => ContextMenu,
        0x72 => Help,
        0x73 => Home,
        0x74 => PageUp,
        0x75 => Delete,
        0x77 => End,
        0x79 => PageDown,
        0x7B => ArrowLeft,
        0x7C => ArrowRight,
        0x7D => ArrowDown,
        0x7E => ArrowUp,
        0x7A => F1,
        0x78 => F2,
        0x63 => F3,
        0x76 => F4,
        0x60 => F5,
        0x61 => F6,
        0x62 => F7,
        0x64 => F8,
        0x65 => F9,
        0x6D => F10,
        0x67 => F11,
        0x6F => F12,
        0x69 => F13,
        0x6B => F14,
        0x71 => F15,
        0x6A => F16,
        0x40 => F17,
        0x4F => F18,
        0x50 => F19,
        0x5A => F20,
        _ => return None,
    })
}

pub fn location(key_code: u16) -> Location {
    match key_code {
        0x37 | 0x38 | 0x3A | 0x3B => Location::Left,
        0x36 | 0x3C | 0x3D | 0x3E => Location::Right,
        0x41 | 0x43 | 0x45 | 0x47 | 0x4B | 0x4C | 0x4E | 0x51..=0x59 | 0x5B | 0x5C | 0x5F => {
            Location::Numpad
        }
        _ => Location::Standard,
    }
}

pub fn modifiers(flags: NSEventModifierFlags) -> Modifiers {
    let mut modifiers = Modifiers::empty();
    if flags.contains(NSEventModifierFlags::Shift) {
        modifiers |= Modifiers::SHIFT;
    }
    if flags.contains(NSEventModifierFlags::Control) {
        modifiers |= Modifiers::CONTROL;
    }
    if flags.contains(NSEventModifierFlags::Option) {
        modifiers |= Modifiers::ALT;
    }
    if flags.contains(NSEventModifierFlags::Command) {
        modifiers |= Modifiers::META;
    }
    if flags.contains(NSEventModifierFlags::CapsLock) {
        modifiers |= Modifiers::CAPS_LOCK;
    }
    if flags.contains(NSEventModifierFlags::Function) {
        modifiers |= Modifiers::FN;
    }
    modifiers
}

/// keyDown: / keyUp: のキーの値。
pub fn key(event: &NSEvent) -> Key {
    let key_code = event.keyCode();
    if let Some(named) = named_key(key_code) {
        return Key::Named(named);
    }

    // Control 併用時は characters が制御文字（\u{1} など）になるため、修飾を除いた文字を使う
    let characters = if event
        .modifierFlags()
        .contains(NSEventModifierFlags::Control)
    {
        event.charactersIgnoringModifiers()
    } else {
        event.characters()
    };
    match characters.map(|s| s.to_string()) {
        Some(text) if !text.is_empty() && !text.chars().any(is_private_use) => Key::Character(text),
        // デッドキー（Option+E など）は文字が空になる
        Some(text) if text.is_empty() => Key::Named(NamedKey::Dead),
        _ => Key::Named(NamedKey::Unidentified),
    }
}

/// flagsChanged: で、押された（離された）修飾キーとその状態。
pub fn modifier_key_state(event: &NSEvent) -> Option<(Key, bool)> {
    let key_code = event.keyCode();
    let flags = event.modifierFlags();
    let (named, flag) = match key_code {
        0x36 | 0x37 => (NamedKey::Meta, NSEventModifierFlags::Command),
        0x38 | 0x3C => (NamedKey::Shift, NSEventModifierFlags::Shift),
        0x3A | 0x3D => (NamedKey::Alt, NSEventModifierFlags::Option),
        0x3B | 0x3E => (NamedKey::Control, NSEventModifierFlags::Control),
        0x39 => (NamedKey::CapsLock, NSEventModifierFlags::CapsLock),
        0x3F => (NamedKey::Fn, NSEventModifierFlags::Function),
        _ => return None,
    };
    Some((Key::Named(named), flags.contains(flag)))
}

/// 矢印キーなどで characters に入る AppKit の私用領域の文字（U+F700〜U+F8FF）。
fn is_private_use(c: char) -> bool {
    ('\u{F700}'..='\u{F8FF}').contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_jis_keys() {
        assert_eq!(code(0x66), Code::Lang2);
        assert_eq!(code(0x68), Code::Lang1);
        assert_eq!(named_key(0x68), Some(NamedKey::KanaMode));
        assert_eq!(code(0x5D), Code::IntlYen);
    }

    #[test]
    fn locates_modifiers_and_numpad() {
        assert_eq!(location(0x38), Location::Left);
        assert_eq!(location(0x3C), Location::Right);
        assert_eq!(location(0x52), Location::Numpad);
        assert_eq!(location(0x00), Location::Standard);
    }
}
