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

/// 検索エンジン（アドレスバーなどに URL でないものを入力したときに使う）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchEngine {
    #[default]
    Google,
    Bing,
    DuckDuckGo,
    YahooJapan,
    Brave,
}

impl SearchEngine {
    pub const ALL: [SearchEngine; 5] = [
        SearchEngine::Google,
        SearchEngine::Bing,
        SearchEngine::DuckDuckGo,
        SearchEngine::YahooJapan,
        SearchEngine::Brave,
    ];

    /// 保存に使う名前
    pub fn key(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Bing => "bing",
            Self::DuckDuckGo => "duckduckgo",
            Self::YahooJapan => "yahoo-japan",
            Self::Brave => "brave",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|engine| engine.key() == key)
    }

    /// 画面に出す名前
    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Bing => "Bing",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::YahooJapan => "Yahoo! JAPAN",
            Self::Brave => "Brave Search",
        }
    }

    /// トップページ（起動して開くタブがないときに開く）
    pub fn home(self) -> &'static str {
        match self {
            Self::Google => "https://www.google.com/",
            Self::Bing => "https://www.bing.com/",
            Self::DuckDuckGo => "https://duckduckgo.com/",
            Self::YahooJapan => "https://www.yahoo.co.jp/",
            Self::Brave => "https://search.brave.com/",
        }
    }

    /// `query` を検索する URL
    pub fn search_url(self, query: &str) -> Option<Url> {
        let (base, key) = match self {
            Self::Google => ("https://www.google.com/search", "q"),
            Self::Bing => ("https://www.bing.com/search", "q"),
            Self::DuckDuckGo => ("https://duckduckgo.com/", "q"),
            Self::YahooJapan => ("https://search.yahoo.co.jp/search", "p"),
            Self::Brave => ("https://search.brave.com/search", "q"),
        };
        let mut url = Url::parse(base).ok()?;
        url.query_pairs_mut().append_pair(key, query);
        Some(url)
    }
}

/// アドレスバーの入力を開く URL に変換する。
///
/// - スキーム付きの URL はそのまま使う
/// - `example.com` や `localhost:8000` のようなホスト名らしき入力は https（localhost は http）を補う
/// - それ以外は `engine` で検索する
pub fn resolve_location(input: &str, engine: SearchEngine) -> Option<Url> {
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

    engine.search_url(input)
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
        resolve_location(input, SearchEngine::DuckDuckGo)
            .unwrap()
            .to_string()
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
        assert!(resolve_location("   ", SearchEngine::Google).is_none());
    }

    #[test]
    fn searches_with_the_chosen_engine() {
        let search = |engine| resolve_location("rust servo", engine).unwrap().to_string();
        assert_eq!(
            search(SearchEngine::Google),
            "https://www.google.com/search?q=rust+servo"
        );
        assert_eq!(
            search(SearchEngine::YahooJapan),
            "https://search.yahoo.co.jp/search?p=rust+servo"
        );
        assert_eq!(SearchEngine::default(), SearchEngine::Google, "default");
        for engine in SearchEngine::ALL {
            assert_eq!(
                SearchEngine::from_key(engine.key()),
                Some(engine),
                "key round trip"
            );
        }
    }
}
