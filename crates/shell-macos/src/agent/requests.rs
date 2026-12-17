// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Cookie を付けた問い合わせ（fetch）、ファイルの欄への受け渡し（upload_file）、まとめて呼ぶ操作（batch）。
//!
//! - fetch: ページから送る（Cookie も CORS もページと同じ）。GET・HEAD は尋ねず、ほかは送る中身を見せて毎回尋ねる。
//! - upload_file: スペースの作業フォルダの中のファイルだけを渡せる。渡すファイルの名前を見せて毎回尋ねる。
//! - batch: 呼び出しを順に実行する。確認はそれぞれの呼び出しで通す。最初のエラーで止める。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use noctis_agent::mcp::Content;
use objc2::rc::Retained;
use objc2_foundation::{NSData, NSDataBase64EncodingOptions};
use objc2_web_kit::WKWebView;
use serde_json::{Value, json};

use super::exec::{Call, run_page_function, run_page_function_async, settle};
use super::with_session;

/// fetch が返す応答の文字数の既定値
const DEFAULT_FETCH_CHARS: u64 = 20_000;

/// 確認のカードに見せる、送る中身の文字数の上限
const REASON_BODY_CHARS: usize = 200;

/// upload_file で一度に渡せるファイルの数と、合計の大きさ（バイト）
const MAX_UPLOAD_FILES: usize = 10;
const MAX_UPLOAD_BYTES: u64 = 20 * 1024 * 1024;

/// batch で一度に呼べる数
const MAX_BATCH_CALLS: usize = 20;

/// fetch の HTTP メソッド（大文字。省いたら GET）
fn method(call: &Call) -> String {
    call.arguments["method"]
        .as_str()
        .unwrap_or("GET")
        .trim()
        .to_ascii_uppercase()
}

/// fetch で尋ねる理由（GET・HEAD は尋ねないので None）
pub(super) fn fetch_reason(call: &Call) -> Option<String> {
    let method = method(call);
    if matches!(method.as_str(), "GET" | "HEAD") {
        return None;
    }
    let url = call.arguments["url"].as_str().unwrap_or_default();
    let body = call.arguments["body"].as_str().unwrap_or_default();
    let mut reason = format!("Cookie を付けた {method} の送信（{url}）");
    if !body.is_empty() {
        let shown: String = body.chars().take(REASON_BODY_CHARS).collect();
        let more = if body.chars().count() > REASON_BODY_CHARS {
            "…"
        } else {
            ""
        };
        reason.push_str("\n送る内容: ");
        reason.push_str(&shown);
        reason.push_str(more);
    }
    Some(reason)
}

/// 確認を通った fetch を実行する
pub(super) fn run_fetch(call: Call, web_view: &WKWebView) {
    let text = |name: &str| {
        call.arguments[name]
            .as_str()
            .map_or(Value::Null, |s| Value::String(s.to_owned()))
    };
    let headers = match &call.arguments["headers"] {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| {
                    let v = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                    (k.clone(), Value::String(v))
                })
                .collect(),
        ),
        _ => json!({}),
    };
    let max = call.arguments["max_chars"]
        .as_u64()
        .unwrap_or(DEFAULT_FETCH_CHARS)
        .max(1);
    let expression = format!(
        "request({}, {}, {headers}, {}, {max})",
        text("url"),
        Value::String(method(&call)),
        text("body"),
    );
    run_page_function_async(web_view, &expression, move |result| match result {
        Ok(value) => call.text(&value),
        Err(message) => call.finish(Err(format!("the request failed: {message}"))),
    });
}

/// セッションのスペースの作業フォルダ
fn work_folder(call: &Call) -> Result<PathBuf, String> {
    let space = with_session(call.session, |s| s.space().to_owned())
        .ok_or_else(|| "this session has ended".to_owned())?;
    let name = crate::space::get(&space).map_or_else(String::new, |s| s.name);
    crate::window::space_terminal::space_directory(&space, &name)
        .ok_or_else(|| "the working folder is not available".to_owned())
}

/// 渡すファイル（作業フォルダの中のものだけ）。作業フォルダの外を指すもの（.. やリンク）は断る
fn upload_paths(call: &Call) -> Result<Vec<PathBuf>, String> {
    let folder = work_folder(call)?;
    let folder = folder.canonicalize().map_err(|_| {
        "the working folder does not exist yet; open the space's terminal once".to_owned()
    })?;
    let list = call.arguments["paths"]
        .as_array()
        .ok_or_else(|| "paths must be an array of file paths".to_owned())?;
    if list.is_empty() || list.len() > MAX_UPLOAD_FILES {
        return Err(format!("pass 1 to {MAX_UPLOAD_FILES} paths"));
    }
    let mut paths = Vec::new();
    let mut total = 0;
    for item in list {
        let text = item.as_str().unwrap_or_default();
        let path = folder
            .join(text)
            .canonicalize()
            .map_err(|_| format!("no such file in the working folder: {text}"))?;
        if !path.starts_with(&folder) {
            return Err(format!("{text} is outside the working folder"));
        }
        let size = std::fs::metadata(&path)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .map(|m| m.len())
            .ok_or_else(|| format!("{text} is not a file"))?;
        total += size;
        paths.push(path);
    }
    if total > MAX_UPLOAD_BYTES {
        return Err(format!(
            "the files are too large (at most {} MB in total)",
            MAX_UPLOAD_BYTES / 1024 / 1024
        ));
    }
    Ok(paths)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// upload_file で尋ねる理由（渡すファイルが正しくなければエラー）
pub(super) fn upload_reason(call: &Call) -> Result<String, String> {
    let names: Vec<String> = upload_paths(call)?.iter().map(|p| file_name(p)).collect();
    Ok(format!(
        "作業フォルダのファイル（{}）をページに渡す",
        names.join("、")
    ))
}

/// 拡張子から MIME タイプを決める（分からなければ application/octet-stream）
fn mime_type(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .map_or_default(|e| e.to_string_lossy().to_ascii_lowercase());
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// 確認を通った upload_file を実行する
pub(super) fn run_upload(call: Call, web_view: Retained<WKWebView>) {
    let paths = match upload_paths(&call) {
        Ok(paths) => paths,
        Err(message) => return call.finish(Err(message)),
    };
    let mut files = Vec::new();
    for path in &paths {
        let Ok(bytes) = std::fs::read(path) else {
            return call.finish(Err(format!("cannot read {}", file_name(path))));
        };
        let data = NSData::with_bytes(&bytes)
            .base64EncodedStringWithOptions(NSDataBase64EncodingOptions(0))
            .to_string();
        files.push(json!({ "name": file_name(path), "type": mime_type(path), "data": data }));
    }
    let reference = Value::String(
        call.arguments["ref"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    );
    let expression = format!("upload({reference}, {})", Value::Array(files));
    let target = web_view.clone();
    run_page_function(&target, &expression, move |result| match result {
        Ok(value) => settle(
            call,
            web_view,
            value["done"].as_str().unwrap_or("attached").to_owned(),
        ),
        Err(message) => call.finish(Err(message)),
    });
}

/// まとめて呼ぶ操作を始める
pub(super) fn batch(call: Call) {
    let Some(list) = call.arguments["calls"].as_array() else {
        return call.finish(Err("calls must be an array of {tool, arguments}".into()));
    };
    if list.is_empty() || list.len() > MAX_BATCH_CALLS {
        return call.finish(Err(format!("pass 1 to {MAX_BATCH_CALLS} calls")));
    }
    let mut steps = VecDeque::new();
    for item in list {
        let Some(tool) = item["tool"].as_str() else {
            return call.finish(Err("each call needs a tool name".into()));
        };
        if tool == "batch" {
            return call.finish(Err("batch cannot be nested".into()));
        }
        let arguments = item.get("arguments").cloned().unwrap_or_else(|| json!({}));
        steps.push_back((tool.to_owned(), arguments));
    }
    run_step(call, steps, Vec::new());
}

/// 次の呼び出しを実行する（終わったら、その次へ進む）
fn run_step(call: Call, mut rest: VecDeque<(String, Value)>, mut results: Vec<Content>) {
    let Some((tool, arguments)) = rest.pop_front() else {
        return call.finish(Ok(results));
    };
    let session = call.session;
    let number = results
        .iter()
        .filter(|c| matches!(c, Content::Text(t) if t.starts_with('[')))
        .count()
        + 1;
    let inner = Call::nested(
        session,
        tool.clone(),
        arguments,
        Box::new(move |text| {
            let (contents, failed) = parse_tool_result(&text);
            let label = if failed { " (error)" } else { "" };
            results.push(Content::Text(format!("[{number}] {tool}{label}")));
            results.extend(contents);
            if failed {
                if !rest.is_empty() {
                    results.push(Content::Text(format!(
                        "Stopped at the error: the remaining {} call(s) were not run.",
                        rest.len()
                    )));
                }
                return call.finish(Ok(results));
            }
            run_step(call, rest, results);
        }),
    );
    super::exec::run(inner);
}

/// MCP の返答の JSON から、中身と、エラーかを取り出す
fn parse_tool_result(text: &str) -> (Vec<Content>, bool) {
    let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let result = &value["result"];
    let contents = result["content"].as_array().map_or_default(|items| {
        items
            .iter()
            .filter_map(|item| match item["type"].as_str() {
                Some("text") => Some(Content::Text(item["text"].as_str()?.to_owned())),
                Some("image") => Some(Content::Jpeg(item["data"].as_str()?.to_owned())),
                _ => None,
            })
            .collect()
    });
    (contents, result["isError"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tool_results() {
        let text =
            noctis_agent::mcp::tool_result(&Value::Null, &[Content::Text("hi".into())], true);
        let (contents, failed) = parse_tool_result(&text);
        assert!(failed);
        assert!(matches!(&contents[..], [Content::Text(t)] if t == "hi"));
    }

    #[test]
    fn guesses_mime_types() {
        assert_eq!(mime_type(Path::new("a/B.PNG")), "image/png");
        assert_eq!(mime_type(Path::new("noext")), "application/octet-stream");
    }
}
