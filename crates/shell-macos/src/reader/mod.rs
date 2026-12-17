// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! リーダーモード。ページの HTML（スクリプトが書き換えた後の DOM）を取り出し、dom_smoothie
//! （Mozilla の Readability.js を Rust に移したもの）で本文を選んで、読みやすい組版の Web ビューを
//! ページの上に重ねて見せる。本文はスペースの作業フォルダの `clips/` に Markdown で保存できる
//! （エージェントからも読める）。
//!
//! 重ねる Web ビューは JavaScript を切り、外部の読み込みは画像と動画だけにする（CSP）。
//! リンクは重ねたビューの中では開かず、タブで開く。

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEventModifierFlags, NSResponder, NSView};
use objc2_foundation::{NSError, NSLocale, NSObject, NSRect, NSString, NSURL};
use objc2_web_kit::{
    WKContentWorld, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationType, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};

use crate::cocoa::{NavigationActionExt, WebViewExt};

/// ページの HTML を返すスクリプト
const HTML_SCRIPT: &str = "document.documentElement.outerHTML";

/// 本文の候補にする塊の最小の文字数（Readability.js の既定は 500。日本語は字数が少なく済むので下げる）
const CHAR_THRESHOLD: usize = 300;

/// 本文を取り出すスクリプトを動かす WKContentWorld の名前（Web インスペクタにもこの名前で出る）
const CONTENT_WORLD: &str = "noctis リーダー";

/// 重ねた表示の中の操作のリンクの頭（後ろは save か close）
const READER_SCHEME: &str = "noctis-reader:";

/// 保存する作業フォルダの中のフォルダ名
pub(crate) const CLIPS_DIR: &str = "clips";

/// ファイル名に使う題名の最大の文字数
const FILE_TITLE_MAX_CHARS: usize = 50;

/// 取り出した本文
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Article {
    pub(crate) title: String,
    pub(crate) byline: String,
    pub(crate) site_name: String,
    pub(crate) lang: String,
    pub(crate) dir: String,
    pub(crate) published: String,
    /// 表示用の HTML
    pub(crate) html: String,
    pub(crate) markdown: String,
}

impl Article {
    /// ページの HTML から本文を取り出す（見つからなければ None）。`url` は相対の URL を直す基準
    pub(crate) fn parse(html: &str, url: &str) -> Option<Self> {
        let config = dom_smoothie::Config {
            char_threshold: CHAR_THRESHOLD,
            text_mode: dom_smoothie::TextMode::Markdown,
            ..dom_smoothie::Config::default()
        };
        let base = url::Url::parse(url)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"));
        let mut readability =
            dom_smoothie::Readability::new(html, base.as_ref().map(url::Url::as_str), Some(config))
                .ok()?;
        let parsed = readability.parse().ok()?;
        let article = Self {
            title: parsed.title,
            byline: parsed.byline.unwrap_or_default(),
            site_name: parsed.site_name.unwrap_or_default(),
            lang: parsed.lang.unwrap_or_default(),
            dir: parsed.dir.unwrap_or_default(),
            published: parsed.published_time.unwrap_or_default(),
            html: parsed.content.to_string(),
            markdown: unescape_link_targets(&parsed.text_content),
        };
        (!article.html.trim().is_empty()).then_some(article)
    }
}

/// Markdown のリンク・画像の行き先（`](…)` の中）に残った `&amp;` を `&` に戻す
/// （dom_smoothie は属性の値をエスケープしたまま出すことがある）
fn unescape_link_targets(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(start) = rest.find("](") {
        let (before, after) = rest.split_at(start + 2);
        out.push_str(before);
        let end = after.find(')').unwrap_or(after.len());
        out.push_str(&after[..end].replace("&amp;", "&"));
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

thread_local! {
    /// 本文を取り出すスクリプトを動かす WKContentWorld（メインスレッドだけで使う）
    static WORLD: std::cell::OnceCell<Retained<WKContentWorld>> = const { std::cell::OnceCell::new() };
}

/// ページの本文を取り出して `done` に渡す（見つからなければ None）
pub(crate) fn extract(web_view: &WKWebView, done: impl Fn(Option<Article>) + 'static) {
    let world = WORLD.with(|world| {
        world
            .get_or_init(|| {
                // SAFETY: 名前の文字列を渡すだけ
                unsafe {
                    WKContentWorld::worldWithName(
                        &NSString::from_str(CONTENT_WORLD),
                        web_view.mtm(),
                    )
                }
            })
            .clone()
    });
    let url = web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string());
    let completion = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
        // SAFETY: WebKit がメインスレッドで、結果（文字列か nil）を渡して呼ぶ
        let html = unsafe { result.as_ref() }
            .and_then(|r| r.downcast_ref::<NSString>())
            .map(ToString::to_string);
        done(html.and_then(|html| Article::parse(&html, &url)));
    });
    // SAFETY: 文字列、メインフレーム（nil）、world、型の合った完了ハンドラを渡すだけ
    unsafe {
        web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(HTML_SCRIPT),
            None,
            &world,
            Some(&completion),
        );
    }
}

/// HTML の文字列として安全にする
fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 重ねて見せる HTML。`can_save` なら見出しに「Markdown で保存」を出す
pub(crate) fn reader_html(article: &Article, url: &str, can_save: bool) -> String {
    let host = url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default();
    let site = if article.site_name.is_empty() {
        host
    } else {
        article.site_name.clone()
    };
    let byline = if article.byline.is_empty() {
        String::new()
    } else {
        format!("<p class=\"byline\">{}</p>", escape_html(&article.byline))
    };
    let save = if can_save {
        "<a href=\"noctis-reader:save\">Markdown で作業フォルダに保存</a>"
    } else {
        ""
    };
    let lang = if article.lang.is_empty() {
        "ja"
    } else {
        &article.lang
    };
    let dir = if article.dir == "rtl" { "rtl" } else { "ltr" };
    format!(
        r#"<!DOCTYPE html>
<html lang="{lang}" dir="{dir}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src http: https: data:; media-src http: https:; style-src 'unsafe-inline'">
<title>{title}</title>
<style>{style}</style>
</head>
<body>
<nav><span class="site">{site}</span><span class="actions">{save}<a href="noctis-reader:close">閉じる</a></span></nav>
<main>
<h1>{title}</h1>
{byline}
<article>{content}</article>
</main>
</body>
</html>"#,
        title = escape_html(&article.title),
        style = READER_STYLE,
        site = escape_html(&site),
        content = article.html,
    )
}

/// 重ねて見せる表示の組版（ライトとダークを作り分ける）
const READER_STYLE: &str = r"
:root { color-scheme: light dark; --text: #1d1d1f; --sub: #6e6e73; --bg: #fbfbfa; --line: rgba(0,0,0,.1); --link: #0a66d8; --code: rgba(0,0,0,.05); }
@media (prefers-color-scheme: dark) { :root { --text: #e8e8ea; --sub: #9a9aa0; --bg: #1e1e20; --line: rgba(255,255,255,.12); --link: #6cb2ff; --code: rgba(255,255,255,.07); } }
html { background: var(--bg); }
body { margin: 0; color: var(--text); font: 18px/1.85 -apple-system, 'Hiragino Sans', system-ui, sans-serif; -webkit-font-smoothing: antialiased; }
nav { position: sticky; top: 0; display: flex; justify-content: space-between; gap: 16px; padding: 10px 20px; font-size: 13px; line-height: 1.4; color: var(--sub); background: var(--bg); border-bottom: 1px solid var(--line); }
nav .actions { display: flex; gap: 16px; white-space: nowrap; }
nav a { color: var(--link); text-decoration: none; }
main { max-width: 40em; margin: 0 auto; padding: 32px 24px 96px; }
h1 { font-size: 1.75em; line-height: 1.35; margin: 0 0 .4em; }
.byline { color: var(--sub); font-size: .85em; margin: 0 0 2em; }
article a { color: var(--link); }
article img, article video { max-width: 100%; height: auto; border-radius: 6px; }
article figure { margin: 1.5em 0; }
article figcaption { color: var(--sub); font-size: .85em; text-align: center; }
article pre { overflow-x: auto; padding: 12px 14px; border-radius: 8px; background: var(--code); font-size: .82em; line-height: 1.6; }
article code { font-family: ui-monospace, Menlo, monospace; font-size: .9em; }
article :not(pre) > code { padding: .1em .3em; border-radius: 4px; background: var(--code); }
article blockquote { margin: 1.2em 0; padding-left: 1em; border-left: 3px solid var(--line); color: var(--sub); }
article table { border-collapse: collapse; display: block; overflow-x: auto; font-size: .9em; }
article th, article td { border: 1px solid var(--line); padding: 6px 10px; }
article h2, article h3, article h4 { line-height: 1.4; margin-top: 1.8em; }
";

/// 保存するファイル名（`2026-12-17-題名.md`。題名の記号は `-` にする）
pub(crate) fn clip_file_name(date: &str, title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.chars().count() >= FILE_TITLE_MAX_CHARS {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        format!("{date}-clip.md")
    } else {
        format!("{date}-{slug}.md")
    }
}

/// YAML の文字列（ダブルクォート）にする
fn yaml_string(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', " ")
    )
}

/// 保存する Markdown（先頭に題名・URL・保存した日時の front matter を付ける）
pub(crate) fn markdown_document(article: &Article, url: &str, saved: &str) -> String {
    let mut front = vec![
        format!("title: {}", yaml_string(&article.title)),
        format!("url: {}", yaml_string(url)),
    ];
    if !article.site_name.is_empty() {
        front.push(format!("site: {}", yaml_string(&article.site_name)));
    }
    if !article.byline.is_empty() {
        front.push(format!("author: {}", yaml_string(&article.byline)));
    }
    if !article.published.is_empty() {
        front.push(format!("published: {}", yaml_string(&article.published)));
    }
    front.push(format!("saved: {}", yaml_string(saved)));
    format!(
        "---\n{}\n---\n\n# {}\n\n{}\n",
        front.join("\n"),
        article.title.replace('\n', " "),
        article.markdown
    )
}

/// 作業フォルダ `dir` の clips/ に保存する（同じ名前があれば -2 などを付ける）。保存したファイルを返す
pub(crate) fn save_clip(dir: &Path, article: &Article, url: &str) -> std::io::Result<PathBuf> {
    let clips = dir.join(CLIPS_DIR);
    std::fs::create_dir_all(&clips)?;
    let (date, saved) = now_strings();
    let name = clip_file_name(&date, &article.title);
    let stem = name.trim_end_matches(".md").to_owned();
    let mut path = clips.join(&name);
    let mut number = 2;
    while path.exists() {
        path = clips.join(format!("{stem}-{number}.md"));
        number += 1;
    }
    std::fs::write(&path, markdown_document(article, url, &saved))?;
    Ok(path)
}

/// 今日の日付（`2026-12-17`）と、いまの日時（ISO 8601、時差つき）
fn now_strings() -> (String, String) {
    let formatter = objc2_foundation::NSDateFormatter::new();
    formatter.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(
        &NSString::from_str("en_US_POSIX"),
    )));
    let now = objc2_foundation::NSDate::now();
    formatter.setDateFormat(Some(&NSString::from_str("yyyy-MM-dd")));
    let date = formatter.stringFromDate(&now).to_string();
    formatter.setDateFormat(Some(&NSString::from_str("yyyy-MM-dd'T'HH:mm:ssXXXXX")));
    let iso = formatter.stringFromDate(&now).to_string();
    (date, iso)
}

/// 重ねた表示の状態
pub(crate) struct ReaderIvars {
    /// 取り出した本文
    article: RefCell<Article>,
    /// 取り出したページの URL（フラグメントを除く。ページが別の URL に移ったら閉じる）
    source: RefCell<String>,
    /// 最初の HTML を読み込み終えたか（それ以降の移動はさせない）
    loaded: Cell<bool>,
}

define_class!(
    /// ページの上に重ねるリーダーモードの表示
    #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisReaderWebView"]
    #[ivars = ReaderIvars]
    pub(crate) struct ReaderWebView;

    unsafe impl NSObjectProtocol for ReaderWebView {}

    unsafe impl WKNavigationDelegate for ReaderWebView {
        /// 最初の表示のほかは移動させない。リンクはタブで開き、noctis-reader: は操作にする
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let initial =
                !self.ivars().loaded.get() && action.navigation_type() == WKNavigationType::Other;
            if initial {
                self.ivars().loaded.set(true);
            } else if action.navigation_type() == WKNavigationType::LinkActivated
                && let Some(url) = action.request_url().and_then(|u| u.absoluteString())
            {
                let new_tab = action
                    .modifier_flags()
                    .contains(NSEventModifierFlags::Command);
                self.link_activated(&url.to_string(), new_tab);
            }
            decision_handler.call((if initial {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }
    }
);

impl ReaderWebView {
    /// 重ねる表示を作り、本文を読み込む。`source` は取り出したページの URL
    pub(crate) fn make(
        mtm: MainThreadMarker,
        frame: NSRect,
        article: Article,
        source: &str,
        can_save: bool,
    ) -> Retained<Self> {
        // SAFETY: 設定のオブジェクトを作り、保存しないデータストアと、JavaScript を切る設定を入れるだけ
        let configuration = unsafe {
            let configuration = WKWebViewConfiguration::new(mtm);
            configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            configuration
                .defaultWebpagePreferences()
                .setAllowsContentJavaScript(false);
            configuration
        };
        let html = reader_html(&article, source, can_save);
        let this = Self::alloc(mtm).set_ivars(ReaderIvars {
            article: RefCell::new(article),
            source: RefCell::new(without_fragment(source)),
            loaded: Cell::new(false),
        });
        // SAFETY: WKWebView の指定イニシャライザを、型どおりの引数で呼ぶ
        let this: Retained<Self> =
            unsafe { msg_send![super(this), initWithFrame: frame, configuration: &*configuration] };
        // SAFETY: デリゲートは弱参照で、自分自身なので先に解放されることはない
        unsafe {
            this.setNavigationDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*this)));
        }
        // 相対の URL（画像など）はページの URL を基準にする
        let base = NSURL::URLWithString(&NSString::from_str(source));
        this.load_html(&html, base.as_deref());
        this
    }

    /// 取り出した本文
    pub(crate) fn article(&self) -> Article {
        self.ivars().article.borrow().clone()
    }

    /// 取り出したページの URL（フラグメントを除く）
    pub(crate) fn source(&self) -> String {
        self.ivars().source.borrow().clone()
    }

    fn link_activated(&self, url: &str, new_tab: bool) {
        let Some(controller) = self
            .window()
            .and_then(|w| crate::window::controller_for_window(&w))
        else {
            return;
        };
        if let Some(action) = url.strip_prefix(READER_SCHEME) {
            match action {
                "save" => controller.save_reader_clip(self),
                "close" => controller.close_reader_view(self),
                _ => {}
            }
            return;
        }
        let Ok(parsed) = url::Url::parse(url) else {
            return;
        };
        if matches!(parsed.scheme(), "http" | "https") {
            controller.open_reader_link(self, &parsed, new_tab);
        }
    }
}

/// URL からフラグメント（# 以降）を除く
pub(crate) fn without_fragment(url: &str) -> String {
    url.split('#').next().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_use_date_and_title() {
        assert_eq!(
            clip_file_name("2026-12-17", "Rust の所有権: 入門"),
            "2026-12-17-Rust-の所有権-入門.md"
        );
        assert_eq!(clip_file_name("2026-12-17", "!!!"), "2026-12-17-clip.md");
        let long = "あ".repeat(80);
        let name = clip_file_name("2026-12-17", &long);
        assert_eq!(name.chars().count(), "2026-12-17-".len() + 50 + ".md".len());
    }

    #[test]
    fn markdown_has_front_matter() {
        let article = Article {
            title: "題名 \"引用\"".into(),
            site_name: "Example".into(),
            markdown: "本文".into(),
            ..Article::default()
        };
        let doc = markdown_document(
            &article,
            "https://example.com/a",
            "2026-12-17T10:00:00+09:00",
        );
        assert!(doc.starts_with("---\ntitle: \"題名 \\\"引用\\\"\"\nurl: \"https://example.com/a\"\nsite: \"Example\"\nsaved: "));
        assert!(doc.ends_with("---\n\n# 題名 \"引用\"\n\n本文\n"));
    }

    #[test]
    fn reader_html_escapes_title() {
        let article = Article {
            title: "<b>x</b>".into(),
            html: "<p>本文</p>".into(),
            ..Article::default()
        };
        let html = reader_html(&article, "https://example.com/", false);
        assert!(html.contains("<h1>&lt;b&gt;x&lt;/b&gt;</h1>"));
        assert!(html.contains("<p>本文</p>"));
        assert!(!html.contains("noctis-reader:save"));
    }

    #[test]
    fn parses_article() {
        let paragraph =
            "これは本文の段落です。リーダーモードで読みやすく表示するための文章が続きます。"
                .repeat(8);
        let html = format!(
            "<html lang=\"ja\"><head><title>題名</title></head><body><nav>メニュー</nav>\
             <article><h1>題名</h1><p>{paragraph}</p><p>{paragraph}<a href=\"/next?a=1&amp;b=2\">次へ</a></p></article></body></html>"
        );
        let article = Article::parse(&html, "https://example.com/post").expect("本文がある");
        assert_eq!(article.title, "題名");
        assert!(
            article
                .markdown
                .contains("(https://example.com/next?a=1&b=2)"),
            "{}",
            article.markdown
        );
        assert!(!article.html.contains("メニュー"));
        assert_eq!(
            Article::parse("<html><body></body></html>", "https://example.com/"),
            None
        );
    }

    #[test]
    fn unescapes_only_link_targets() {
        assert_eq!(
            unescape_link_targets("A &amp; B [x](https://a/?p=1&amp;q=2) ![i](https://b/&amp;)"),
            "A &amp; B [x](https://a/?p=1&q=2) ![i](https://b/&)"
        );
        assert_eq!(without_fragment("https://a/b#c"), "https://a/b");
    }
}
