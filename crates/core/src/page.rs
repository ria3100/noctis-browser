// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! noctis が自分で出すページ（エラーページ）と、ページの題名から作るファイル名。

/// エラーページの共通のスタイル（ダーク表示にも合わせる）
const ERROR_PAGE_STYLE: &str = "body{font:15px -apple-system,sans-serif;color:#555;max-width:560px;margin:15vh auto;padding:0 24px}\
     h1{font-size:22px;color:#222}a{color:#06c}.actions{margin-top:28px;display:flex;gap:16px;align-items:center}\
     .back{font:inherit;padding:6px 16px;border-radius:6px;border:0;background:#06c;color:#fff;cursor:pointer}\
     @media(prefers-color-scheme:dark){body{background:#1e1e1e;color:#aaa}h1{color:#eee}a{color:#4af}}";

/// ファイル名に使えるページの題名の長さの上限（文字数）。長すぎる名前は保存できない
const MAX_FILE_STEM_CHARS: usize = 120;

/// HTML の本文に入れる文字列の `&` `<` `>` を文字参照にする（属性値には使わない）
#[must_use]
pub fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// ページを開けなかったときのページ。`description` は OS が返したエラーの説明
#[must_use]
pub fn error_page(description: &str) -> String {
    let description = escape_html(description);
    format!(
        "<!doctype html><meta charset=utf-8><title>ページを開けません</title>\
         <style>{ERROR_PAGE_STYLE}</style>\
         <h1>ページを開けません</h1><p>{description}</p>"
    )
}

/// 証明書を確認できなかったときのページ。
/// `proceed_href` は「危険性を理解した上で表示する」のリンク先
#[must_use]
pub fn certificate_error_page(host: &str, reason: &str, proceed_href: &str) -> String {
    let host = escape_html(host);
    format!(
        "<!doctype html><meta charset=utf-8><title>接続は安全ではありません</title>\
         <style>{ERROR_PAGE_STYLE}</style>\
         <h1>接続は安全ではありません</h1>\
         <p>「{host}」の証明書を確認できませんでした。{reason}</p>\
         <p>第三者がこのサイトになりすまし、パスワードやクレジットカード番号などを盗もうとしている可能性があります。</p>\
         <div class=actions><button class=back onclick=\"history.back()\">戻る</button>\
         <a href=\"{proceed_href}\">危険性を理解した上で表示する</a></div>"
    )
}

/// ページの題名から、保存するファイルの名前（拡張子なし）を作る。
/// パスの区切りや制御文字は `_` にし、先頭の `.` と前後の空白を除く。空なら「ページ」
#[must_use]
pub fn file_stem(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| {
            if c == '/' || c == ':' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim().trim_start_matches('.');
    let stem: String = stem.chars().take(MAX_FILE_STEM_CHARS).collect();
    if stem.is_empty() {
        "ページ".to_owned()
    } else {
        stem
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup() {
        assert_eq!(escape_html("<a & b>"), "&lt;a &amp; b&gt;");
    }

    #[test]
    fn error_page_escapes_description() {
        let page = error_page("<script>");
        assert!(page.contains("&lt;script&gt;"), "{page}");
        assert!(!page.contains("<script>"), "{page}");
    }

    #[test]
    fn certificate_page_links_to_proceed() {
        let page =
            certificate_error_page("example.com", "期限切れです。", "noctis-proceed-insecure:");
        assert!(page.contains("「example.com」"), "{page}");
        assert!(page.contains("href=\"noctis-proceed-insecure:\""), "{page}");
    }

    #[test]
    fn makes_safe_file_stems() {
        assert_eq!(file_stem("a/b:c"), "a_b_c");
        assert_eq!(file_stem("  .hidden  "), "hidden");
        assert_eq!(file_stem("   "), "ページ");
        assert_eq!(file_stem(&"あ".repeat(200)).chars().count(), 120);
    }
}
