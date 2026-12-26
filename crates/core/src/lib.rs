// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Platform-independent logic: address bar input, tab placement, find/zoom steps, error pages.

#![forbid(unsafe_code)]

pub mod agent_space;
pub mod filter_list;
pub mod find;
pub mod https_only;
pub mod link_display;
pub mod page;
pub mod sidebar_rows;
pub mod space_nav;
pub mod space_swipe;
pub mod spaces;
pub mod split_pairs;
pub mod tab_layout;
pub mod tabs;
pub mod terminal_panel;
pub mod working_folder;
pub mod zoom;

use url::Url;

/// Used when address bar input is not a URL.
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

    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Bing => "Bing",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::YahooJapan => "Yahoo! JAPAN",
            Self::Brave => "Brave Search",
        }
    }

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

    /// Search suggestions endpoint answering `[query, [suggestion, ...]]`; `None` for engines
    /// without one.
    pub fn suggest_url(self, query: &str) -> Option<Url> {
        let (base, key) = match self {
            Self::Google => (
                "https://suggestqueries.google.com/complete/search?client=firefox",
                "q",
            ),
            Self::DuckDuckGo => ("https://duckduckgo.com/ac/?type=list", "q"),
            Self::Brave => ("https://search.brave.com/api/suggest", "q"),
            Self::Bing | Self::YahooJapan => return None,
        };
        let mut url = Url::parse(base).ok()?;
        url.query_pairs_mut().append_pair(key, query);
        Some(url)
    }
}

/// Suggestions from a `suggest_url` response.
pub fn parse_suggestions(body: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value.get(1)?.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// Converts address bar input into a URL to open.
///
/// - Input with a scheme is used as is.
/// - Host-like input (`example.com`, `localhost:8000`) gets https (http for local hosts and
///   private addresses).
/// - Anything else is searched with `engine`.
pub fn resolve_location(input: &str, engine: SearchEngine) -> Option<Url> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    address(input).or_else(|| engine.search_url(input))
}

/// Whether input could reveal a page the user means to visit rather than search for: it opens
/// as an address, or contains a URL. Such input is not sent for search suggestions.
pub fn is_address_like(input: &str) -> bool {
    let input = input.trim();
    input.contains("://") || address(input).is_some()
}

/// The URL that `input` (trimmed) opens as an address, if it is one.
fn address(input: &str) -> Option<Url> {
    if input.is_empty() || input.contains(char::is_whitespace) {
        return None;
    }
    if let Ok(url) = Url::parse(input)
        && matches!(
            url.scheme(),
            "http" | "https" | "file" | "about" | "data" | "noctis"
        )
    {
        return Some(url);
    }
    if !looks_like_host(input) {
        return None;
    }
    let url = Url::parse(&format!("https://{input}")).ok()?;
    // Local hosts and private addresses rarely serve https.
    if url.host().is_some_and(|host| https_only::is_exempt(&host)) {
        return Url::parse(&format!("http://{input}")).ok();
    }
    Some(url)
}

fn host_part(input: &str) -> &str {
    let end = input.find(['/', '?', '#']).unwrap_or(input.len());
    &input[..end]
}

/// The host without its port; an IPv6 address keeps its brackets.
fn host_name(input: &str) -> &str {
    let host = host_part(input);
    if host.starts_with('[') {
        return host.find(']').map_or(host, |end| &host[..=end]);
    }
    host.rsplit_once(':').map_or(host, |(name, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) {
            name
        } else {
            host
        }
    })
}

fn looks_like_host(input: &str) -> bool {
    // An email address would otherwise open as a host with a user name.
    if host_part(input).contains('@') {
        return false;
    }
    let name = host_name(input);
    if is_local(input) || (name.starts_with('[') && name.ends_with(']')) {
        return true;
    }
    if !name.contains('.') || name.starts_with('.') || name.ends_with('.') {
        return false;
    }
    // A numeric last label is only an IPv4 address in full, so "3.14" is searched.
    let numeric = name
        .rsplit('.')
        .next()
        .is_some_and(|label| label.chars().all(|c| c.is_ascii_digit()));
    !numeric || name.parse::<std::net::Ipv4Addr>().is_ok()
}

fn is_local(input: &str) -> bool {
    matches!(host_name(input), "localhost" | "127.0.0.1" | "[::1]")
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
    fn parses_suggestion_responses() {
        assert_eq!(
            parse_suggestions(r#"["rust",["rust book","rustup"],[],{}]"#),
            ["rust book", "rustup"]
        );
        assert_eq!(parse_suggestions("not json"), Vec::<String>::new());
        assert!(SearchEngine::Bing.suggest_url("a").is_none());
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
        assert_eq!(resolve("192.168.1.10"), "http://192.168.1.10/");
        assert_eq!(resolve("printer.local"), "http://printer.local/");
        assert_eq!(resolve("8.8.8.8"), "https://8.8.8.8/");
        assert_eq!(resolve("192.168.1.10:8080/a"), "http://192.168.1.10:8080/a");
        assert_eq!(resolve("[::1]:8080"), "http://[::1]:8080/");
        assert_eq!(resolve("[2001:db8::1]"), "https://[2001:db8::1]/");
        assert_eq!(resolve("example.co.uk:443"), "https://example.co.uk/");
    }

    #[test]
    fn searches_numbers() {
        assert_eq!(resolve("3.14"), "https://duckduckgo.com/?q=3.14");
        assert_eq!(resolve("1.5"), "https://duckduckgo.com/?q=1.5");
        assert_eq!(resolve("1.2.3"), "https://duckduckgo.com/?q=1.2.3");
        assert_eq!(resolve("1.2.3.999"), "https://duckduckgo.com/?q=1.2.3.999");
    }

    #[test]
    fn falls_back_to_search() {
        assert_eq!(
            resolve("rust webkit"),
            "https://duckduckgo.com/?q=rust+webkit"
        );
        assert_eq!(resolve("webkit"), "https://duckduckgo.com/?q=webkit");
        assert_eq!(
            resolve("someone@example.com"),
            "https://duckduckgo.com/?q=someone%40example.com"
        );
    }

    #[test]
    fn tells_addresses_from_searches() {
        assert!(is_address_like("example.com/private?token=1"));
        assert!(is_address_like("see https://example.com/a"));
        assert!(!is_address_like("rust webkit"));
        assert!(!is_address_like("3.14"));
    }

    #[test]
    fn keeps_app_pages() {
        assert_eq!(resolve("noctis://downloads"), "noctis://downloads");
    }

    #[test]
    fn rejects_empty() {
        assert!(resolve_location("   ", SearchEngine::Google).is_none());
    }

    #[test]
    fn searches_with_the_chosen_engine() {
        let search = |engine| resolve_location("rust webkit", engine).unwrap().to_string();
        assert_eq!(
            search(SearchEngine::Google),
            "https://www.google.com/search?q=rust+webkit"
        );
        assert_eq!(
            search(SearchEngine::YahooJapan),
            "https://search.yahoo.co.jp/search?p=rust+webkit"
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
