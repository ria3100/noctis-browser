// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Cookie-bearing `fetch`, `upload_file` into file inputs, and `batch`.
//!
//! - fetch: sent from the page (same cookies and CORS). GET/HEAD to the page's origin are not
//!   confirmed; other requests always are, showing the whole request.
//! - upload_file: only files inside the space's work folder; always confirmed, showing the file names.
//! - batch: runs calls in order, each through its own confirmation; stops at the first error.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use noctis_agent::mcp::Content;
use objc2::rc::Retained;
use objc2_foundation::{NSData, NSDataBase64EncodingOptions};
use objc2_web_kit::WKWebView;
use serde_json::{Value, json};

use super::exec::{
    Call, decode, number, run_page_function, run_page_function_async, settle, text_argument,
};
use super::with_session;
use crate::scripts::{ActionDone, PageCall, UploadFile};

/// Default response length returned by fetch, in characters.
const DEFAULT_FETCH_CHARS: u32 = 20_000;

/// Per-call limits for upload_file: file count and total bytes.
const MAX_UPLOAD_FILES: usize = 10;
const MAX_UPLOAD_BYTES: u64 = 20 * 1024 * 1024;

const MAX_BATCH_CALLS: usize = 20;

/// Uppercased; defaults to GET.
pub(super) fn method(call: &Call) -> String {
    call.arguments["method"]
        .as_str()
        .unwrap_or("GET")
        .trim()
        .to_ascii_uppercase()
}

/// The absolute URL a fetch from the page at `base` goes to; only http(s).
pub(super) fn resolve_url(text: &str, base: Option<&str>) -> Result<url::Url, String> {
    let url = match base.and_then(|base| url::Url::parse(base).ok()) {
        Some(base) => base.join(text),
        None => url::Url::parse(text),
    }
    .map_err(|_| format!("not a valid URL: {text}"))?;
    if matches!(url.scheme(), "http" | "https") {
        Ok(url)
    } else {
        Err("fetch sends requests to http and https URLs only".into())
    }
}

/// The confirmation for a fetch: the method and resolved URL, the headers the agent set and the
/// body, shown whole up to the same length as scripts.
pub(super) fn fetch_reason(call: &Call, url: &url::Url) -> String {
    let mut reason = tr!(
        "agent-risk-fetch",
        method = method(call),
        url = url.as_str()
    );
    let headers = string_map(&call.arguments["headers"]);
    if !headers.is_empty() {
        let lines: Vec<String> = headers
            .iter()
            .map(|(name, value)| format!("{name}: {value}"))
            .collect();
        reason.push('\n');
        reason.push_str(&tr!("agent-risk-fetch-headers", count = headers.len()));
        reason.push('\n');
        reason.push_str(&super::exec::shown_in_confirmation(&lines.join("\n")));
    }
    let body = call.arguments["body"].as_str().unwrap_or_default();
    if !body.is_empty() {
        reason.push('\n');
        reason.push_str(&tr!("agent-risk-fetch-body", length = body.chars().count()));
        reason.push('\n');
        reason.push_str(&super::exec::shown_in_confirmation(body));
    }
    reason
}

pub(super) fn run_fetch(call: Call, key: u64, web_view: &WKWebView) {
    let request = PageCall::Request {
        url: text_argument(&call.arguments, "url"),
        method: method(&call),
        headers: string_map(&call.arguments["headers"]),
        body: call.arguments["body"].as_str().map(str::to_owned),
        max: number(&call.arguments["max_chars"], DEFAULT_FETCH_CHARS).max(1),
        follow: super::exec::follows_redirects(&call),
    };
    run_page_function_async(web_view, &request, move |result| match result {
        Ok(value) if value["redirect_blocked"] == true => super::exec::approve_redirect(call, key),
        Ok(value) => call.text(&value),
        Err(message) => call.finish(Err(format!("the request failed: {message}"))),
    });
}

/// An object of header values as strings (non-string values are written as JSON).
pub(super) fn string_map(value: &Value) -> std::collections::BTreeMap<String, String> {
    value.as_object().map_or_default(|map| {
        map.iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    v.as_str().map_or_else(|| v.to_string(), str::to_owned),
                )
            })
            .collect()
    })
}

/// Work folder of the session's space.
pub(super) fn work_folder(call: &Call) -> Result<PathBuf, String> {
    let space = with_session(call.session, |s| s.space().to_owned())
        .ok_or_else(|| "this session has ended".to_owned())?;
    crate::space::working_folder(&space)
        .ok_or_else(|| "the working folder is not available".to_owned())
}

/// Writes `data` to `folder/name-<milliseconds>.extension` in the work folder.
pub(super) fn save_output(
    call: &Call,
    folder: &str,
    name: &str,
    extension: &str,
    data: &[u8],
) -> Result<PathBuf, String> {
    let folder = work_folder(call)?.join(folder);
    crate::space::secure_working_root();
    write_output(&folder, name, extension, data)
}

fn write_output(
    folder: &Path,
    name: &str,
    extension: &str,
    data: &[u8],
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder)
        .map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let path = folder.join(format!("{name}-{stamp}.{extension}"));
    std::fs::write(&path, data).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

/// Rejects paths that resolve outside the work folder (`..` or symlinks).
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
        let (path, size) = file_in(&folder, item.as_str().unwrap_or_default())?;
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

/// A file inside `folder` (already canonical) and its size.
fn file_in(folder: &Path, text: &str) -> Result<(PathBuf, u64), String> {
    let path = folder
        .join(text)
        .canonicalize()
        .map_err(|_| format!("no such file in the working folder: {text}"))?;
    if !path.starts_with(folder) {
        return Err(format!("{text} is outside the working folder"));
    }
    let size = std::fs::metadata(&path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.len())
        .ok_or_else(|| format!("{text} is not a file"))?;
    Ok((path, size))
}

/// One file of at most the upload limit inside the work folder.
pub(super) fn work_file(call: &Call, text: &str) -> Result<PathBuf, String> {
    let folder = work_folder(call)?.canonicalize().map_err(|_| {
        "the working folder does not exist yet; open the space's terminal once".to_owned()
    })?;
    let (path, size) = file_in(&folder, text)?;
    if size > MAX_UPLOAD_BYTES {
        return Err(format!(
            "{text} is too large (at most {} MB)",
            MAX_UPLOAD_BYTES / 1024 / 1024
        ));
    }
    Ok(path)
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// `path` (inside the work folder) as the confirmation shows it: relative to the work folder.
pub(super) fn shown_path(call: &Call, path: &Path) -> String {
    let folder = work_folder(call).and_then(|f| f.canonicalize().map_err(|e| e.to_string()));
    path_in(folder.ok().as_deref(), path)
}

/// `path` relative to `folder` when inside it, else in full.
fn path_in(folder: Option<&Path>, path: &Path) -> String {
    folder
        .and_then(|folder| path.strip_prefix(folder).ok())
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

pub(super) fn upload_reason(call: &Call) -> Result<String, String> {
    let names: Vec<String> = upload_paths(call)?
        .iter()
        .map(|p| shown_path(call, p))
        .collect();
    Ok(tr!(
        "agent-risk-upload",
        files = names.join(&tr!("agent-list-separator"))
    ))
}

/// Falls back to application/octet-stream.
pub(super) fn mime_type(path: &Path) -> &'static str {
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
        files.push(UploadFile {
            name: file_name(path),
            mime: mime_type(path).to_owned(),
            data,
        });
    }
    let upload = PageCall::Upload {
        reference: text_argument(&call.arguments, "ref"),
        files,
    };
    let target = web_view.clone();
    run_page_function(&target, &upload, move |result| {
        match result.and_then(decode::<ActionDone>) {
            Ok(done) => settle(call, web_view, done.done),
            Err(message) => call.finish(Err(message)),
        }
    });
}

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

/// Runs the next call, then continues with the rest.
fn run_step(call: Call, mut rest: VecDeque<(String, Value)>, mut results: Vec<Content>) {
    let Some((tool, arguments)) = rest.pop_front() else {
        return call.finish(Ok(results));
    };
    let number = results
        .iter()
        .filter(|c| matches!(c, Content::Text(t) if t.starts_with('[')))
        .count()
        + 1;
    let inner = Call::nested(
        call.origin(),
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

/// Extracts the content and the error flag from an MCP tool result.
pub(super) fn parse_tool_result(text: &str) -> (Vec<Content>, bool) {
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

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("noctis-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    #[test]
    fn uploads_come_only_from_the_working_folder() {
        let root = scratch("uploads");
        let folder = root.join("work");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(folder.join("sub/a.txt"), b"abc").unwrap();
        std::fs::write(root.join("secret.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(root.join("secret.txt"), folder.join("link.txt")).unwrap();
        let (path, size) = file_in(&folder, "sub/a.txt").unwrap();
        assert_eq!((path, size), (folder.join("sub/a.txt"), 3));
        assert!(file_in(&folder, "../secret.txt").is_err());
        assert!(file_in(&folder, "sub/../../secret.txt").is_err());
        assert!(file_in(&folder, root.join("secret.txt").to_str().unwrap()).is_err());
        assert!(
            file_in(&folder, "link.txt").is_err(),
            "a link out of the folder"
        );
        assert!(file_in(&folder, "sub").is_err(), "a folder");
        assert!(file_in(&folder, "missing.txt").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn uploads_are_named_by_their_path_in_the_folder() {
        let folder = Path::new("/w/space");
        assert_eq!(
            path_in(Some(folder), Path::new("/w/space/sub/a.txt")),
            "sub/a.txt"
        );
        assert_eq!(
            path_in(Some(folder), Path::new("/elsewhere/a.txt")),
            "/elsewhere/a.txt"
        );
        assert_eq!(path_in(None, Path::new("/w/space/a.txt")), "/w/space/a.txt");
    }

    #[test]
    fn outputs_are_written_into_their_folder() {
        let root = scratch("outputs");
        let folder = root.join("screenshots");
        let path = write_output(&folder, "screenshot", "png", b"png").unwrap();
        assert_eq!(path.parent(), Some(folder.as_path()));
        let name = path.file_stem().unwrap().to_str().unwrap();
        assert!(name.starts_with("screenshot-"));
        assert_eq!(path.extension().unwrap(), "png");
        assert_eq!(std::fs::read(&path).unwrap(), b"png");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn reads_tool_results() {
        let text =
            noctis_agent::mcp::tool_result(&Value::Null, &[Content::Text("hi".into())], true);
        let (contents, failed) = parse_tool_result(&text);
        assert!(failed);
        assert!(matches!(&contents[..], [Content::Text(t)] if t == "hi"));
    }

    #[test]
    fn fetch_urls_are_resolved_against_the_page() {
        let url = resolve_url("/api?x=1", Some("https://a.com/p/q")).unwrap();
        assert_eq!(url.as_str(), "https://a.com/api?x=1");
        let url = resolve_url("https://b.com/", Some("https://a.com/")).unwrap();
        assert_eq!(url.origin().ascii_serialization(), "https://b.com");
        assert!(resolve_url("javascript:alert(1)", Some("https://a.com/")).is_err());
        assert!(
            resolve_url("/x", None).is_err(),
            "nothing to resolve against"
        );
    }

    #[test]
    fn fetch_confirmations_show_the_whole_request() {
        let body = format!("{}evil=1", "a".repeat(300));
        let call = Call::nested(
            super::super::exec::Origin {
                session: super::super::SessionId::from_raw(1),
                connection: 0,
                stops: 0,
            },
            "fetch".into(),
            json!({
                "method": "post",
                "headers": { "X-HTTP-Method-Override": "DELETE" },
                "body": body,
            }),
            Box::new(|_| {}),
        );
        let url = url::Url::parse("https://a.com/api").unwrap();
        let reason = fetch_reason(&call, &url);
        assert!(reason.contains("POST") && reason.contains("https://a.com/api"));
        assert!(reason.contains("X-HTTP-Method-Override: DELETE"), "headers");
        assert!(reason.contains("evil=1"), "the end of a long body");
    }

    #[test]
    fn guesses_mime_types() {
        assert_eq!(mime_type(Path::new("a/B.PNG")), "image/png");
        assert_eq!(mime_type(Path::new("noext")), "application/octet-stream");
    }
}
