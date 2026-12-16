// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! OS に依存しない処理（アドレスバーの入力の解釈、タブの位置、ページ内検索・ズームの段階、エラーページ）。

#![forbid(unsafe_code)]

pub mod find;
pub mod page;
pub mod tabs;
pub mod zoom;

use url::Url;

/// アドレスバーに URL が入力されなかった場合の検索 URL。
/// 設定項目化するまでの暫定値。
const SEARCH_URL: &str = "https://duckduckgo.com/";

/// 既定の検索エンジンの名前（新しいタブのページの入力欄の案内に使う）。
pub const SEARCH_ENGINE_NAME: &str = "DuckDuckGo";

/// 起動時に表示するページ。
pub const DEFAULT_HOME: &str = "https://duckduckgo.com/";

/// アドレスバーの入力を開く URL に変換する。
///
/// - スキーム付きの URL はそのまま使う
/// - `example.com` や `localhost:8000` のようなホスト名らしき入力は https（localhost は http）を補う
/// - それ以外は検索クエリとして扱う
pub fn resolve_location(input: &str) -> Option<Url> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }

    if !input.contains(char::is_whitespace) {
        if let Ok(url) = Url::parse(input)
            && matches!(url.scheme(), "http" | "https" | "file" | "about" | "data")
        {
            return Some(url);
        }

        if looks_like_host(input) {
            let scheme = if is_local(input) { "http" } else { "https" };
            if let Ok(url) = Url::parse(&format!("{scheme}://{input}")) {
                return Some(url);
            }
        }
    }

    let mut url = Url::parse(SEARCH_URL).ok()?;
    url.query_pairs_mut().append_pair("q", input);
    Some(url)
}

fn host_part(input: &str) -> &str {
    let end = input.find(['/', '?', '#']).unwrap_or(input.len());
    &input[..end]
}

fn looks_like_host(input: &str) -> bool {
    let host = host_part(input);
    let name = host.rsplit_once(':').map_or(host, |(name, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) {
            name
        } else {
            host
        }
    });
    is_local(input) || (name.contains('.') && !name.starts_with('.') && !name.ends_with('.'))
}

fn is_local(input: &str) -> bool {
    let host = host_part(input);
    let name = host.split(':').next().unwrap_or(host);
    name == "localhost" || name == "127.0.0.1"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(input: &str) -> String {
        resolve_location(input).unwrap().to_string()
    }

    #[test]
    fn keeps_full_urls() {
        assert_eq!(resolve("https://example.com/a"), "https://example.com/a");
        assert_eq!(resolve("http://example.com"), "http://example.com/");
    }

    #[test]
    fn completes_hosts() {
        assert_eq!(resolve("example.com"), "https://example.com/");
        assert_eq!(
            resolve("example.com/path?q=1"),
            "https://example.com/path?q=1"
        );
        assert_eq!(resolve("localhost:8000"), "http://localhost:8000/");
    }

    #[test]
    fn falls_back_to_search() {
        assert_eq!(
            resolve("rust servo"),
            "https://duckduckgo.com/?q=rust+servo"
        );
        assert_eq!(resolve("servo"), "https://duckduckgo.com/?q=servo");
    }

    #[test]
    fn rejects_empty() {
        assert!(resolve_location("   ").is_none());
    }
}
