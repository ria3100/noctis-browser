// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The hovered link's address as shown at the bottom of the page: readable (`%E3%81%82` shows
//! as あ) without letting the link look as if it led to another site.

use std::fmt::Write as _;

use url::{Position, Url};

/// `url` without user info, with the host as it is (Punycode stays Punycode), and with percent
/// escapes after it decoded except for reserved and other ASCII characters, control, space and
/// direction-changing characters, and bytes that are not UTF-8. Such characters written
/// directly are percent-encoded.
#[must_use]
pub fn link_display(url: &str) -> String {
    let Ok(mut parsed) = Url::parse(url) else {
        return decoded(url, false);
    };
    if parsed.cannot_be_a_base() {
        let scheme = parsed.scheme().len() + 1;
        return format!("{}{}", &url[..scheme], decoded(&url[scheme..], true));
    }
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    format!(
        "{}{}",
        hidden_encoded(&parsed[..Position::BeforePath]),
        decoded(&parsed[Position::BeforePath..], true)
    )
}

/// Characters that are percent-encoded when shown: they could hide text, fake where the address
/// ends or change the order in which it is drawn.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || c.is_whitespace()
        || matches!(
            c,
            '\u{00AD}'
                | '\u{034F}'
                | '\u{061C}'
                | '\u{115F}'
                | '\u{1160}'
                | '\u{17B4}'
                | '\u{17B5}'
                | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FEFF}'
                | '\u{FFA0}'
                | '\u{FFF0}'..='\u{FFFF}'
                | '\u{E0000}'..='\u{E0FFF}'
        )
}

fn encode(c: char, out: &mut String) {
    let mut bytes = [0; 4];
    for byte in c.encode_utf8(&mut bytes).bytes() {
        let _ = write!(out, "%{byte:02X}");
    }
}

fn hidden_encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_hidden(c) {
            encode(c, &mut out);
        } else {
            out.push(c);
        }
    }
    out
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

/// The byte a `%XX` escape at `index` stands for.
fn escaped_byte(bytes: &[u8], index: usize) -> Option<u8> {
    if bytes.get(index) != Some(&b'%') {
        return None;
    }
    Some(hex(*bytes.get(index + 1)?)? * 16 + hex(*bytes.get(index + 2)?)?)
}

/// `text` with the escapes of non-ASCII characters decoded (when `decode`) and hidden characters
/// percent-encoded. ASCII escapes stay, so `%2F`, `%40`, `%25` and the like keep their meaning.
fn decoded(text: &str, decode: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if decode && let Some(first) = escaped_byte(bytes, index).filter(|b| *b >= 0x80) {
            let mut sequence = vec![first];
            let mut next = index + 3;
            while sequence.len() < 4 && std::str::from_utf8(&sequence).is_err() {
                let Some(byte) = escaped_byte(bytes, next).filter(|b| (0x80..0xC0).contains(b))
                else {
                    break;
                };
                sequence.push(byte);
                next += 3;
            }
            if let Some(c) = std::str::from_utf8(&sequence)
                .ok()
                .and_then(|s| s.chars().next())
                .filter(|c| !is_hidden(*c))
            {
                out.push(c);
                index = next;
                continue;
            }
            out.push_str(&text[index..index + 3]);
            index += 3;
            continue;
        }
        let c = text[index..].chars().next().unwrap_or_default();
        if is_hidden(c) {
            encode(c, &mut out);
        } else {
            out.push(c);
        }
        index += c.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::link_display;

    #[test]
    fn user_info_and_its_escapes_do_not_fake_the_host() {
        assert_eq!(
            link_display("https://www.google.com%2Fsignin@evil.example/"),
            "https://evil.example/"
        );
        assert_eq!(
            link_display("https://user:pass@example.com/a"),
            "https://example.com/a"
        );
    }

    #[test]
    fn japanese_paths_stay_readable() {
        assert_eq!(
            link_display("https://ja.wikipedia.org/wiki/%E6%97%A5%E6%9C%AC?q=%E3%81%82#%E8%A6%8B"),
            "https://ja.wikipedia.org/wiki/日本?q=あ#見"
        );
    }

    #[test]
    fn reserved_and_hidden_characters_stay_encoded() {
        assert_eq!(
            link_display("https://a.example/x%2Fy%3Fz%40w%25%20v%23"),
            "https://a.example/x%2Fy%3Fz%40w%25%20v%23"
        );
        // RIGHT-TO-LEFT OVERRIDE, ZERO WIDTH SPACE, IDEOGRAPHIC SPACE, NO-BREAK SPACE, C1 control.
        assert_eq!(
            link_display("https://a.example/%E2%80%AEfdp.exe%E2%80%8B%E3%80%80%C2%A0%C2%85"),
            "https://a.example/%E2%80%AEfdp.exe%E2%80%8B%E3%80%80%C2%A0%C2%85"
        );
    }

    #[test]
    fn hosts_are_not_decoded() {
        assert_eq!(
            link_display("https://xn--wgv71a119e.jp/"),
            "https://xn--wgv71a119e.jp/"
        );
        assert_eq!(
            link_display("https://日本語.jp/"),
            "https://xn--wgv71a119e.jp/"
        );
    }

    #[test]
    fn broken_utf8_stays_encoded() {
        assert_eq!(
            link_display("https://a.example/%E6%97%E6%97%A5%FF%C3"),
            "https://a.example/%E6%97日%FF%C3"
        );
    }

    #[test]
    fn addresses_without_a_host_are_shown_with_the_same_rules() {
        assert_eq!(
            link_display("mailto:a%40b.example?subject=%E4%BB%B6"),
            "mailto:a%40b.example?subject=件"
        );
        assert_eq!(link_display("not a url\u{202E}"), "not%20a%20url%E2%80%AE");
    }
}
