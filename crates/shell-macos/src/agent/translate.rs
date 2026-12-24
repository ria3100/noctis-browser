// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Page translation via an agent (Claude Code or agy).
//!
//! Text chunks are sent as JSON to a lightweight model in one-shot `-p` runs, with tools, MCP and
//! settings disabled, from an empty working directory so no project instructions are loaded.
//!
//! Translations are cached in memory per page (tab) so toggling between original and translated
//! text costs no tokens. A page's cache is dropped on navigation, tab close, or after
//! `CACHE_LIFETIME` without use.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use noctis_agent::adapter::AgentKind;

use super::on_main;
use super::process::{find_program, login_path};

/// Default models: Claude Code's `--model` alias and agy's model (from
/// `AgentKind::models`), which runs at its low thinking level.
pub(crate) const DEFAULT_CLAUDE_MODEL: &str = "haiku";
pub(crate) const DEFAULT_AGY_MODEL: &str = "gemini-4-hydrogen";
const AGY_THINKING_SUFFIX: &str = "-low";

/// Per-request limits: number of chunks and total characters.
pub(crate) const MAX_TEXTS: usize = 40;
pub(crate) const MAX_CHARS: usize = 6000;

/// Idle time after which a page's cached translations are dropped.
const CACHE_LIFETIME: Duration = Duration::from_mins(30);

type Done = Box<dyn FnOnce(Result<Vec<String>, String>)>;

thread_local! {
    /// Callbacks awaiting a reply, by request number. Main thread only.
    static PENDING: RefCell<(u64, HashMap<u64, Done>)> = RefCell::new((0, HashMap::new()));
    /// Cached translations by tab ID. Main thread only.
    static CACHE: RefCell<HashMap<u64, PageCache>> = RefCell::new(HashMap::new());
    /// Generation number for PageCache, so replies arriving after a cache was dropped are not
    /// stored in a newer cache for the same tab.
    static NEXT_CACHE_ID: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Keyed by (agent, model, target language, source text).
struct PageCache {
    id: u64,
    used: Instant,
    entries: HashMap<CacheKey, String>,
}

type CacheKey = (&'static str, String, String, String);

/// Called on navigation and tab close.
pub(crate) fn forget_page(page: u64) {
    CACHE.with(|cache| cache.borrow_mut().remove(&page));
}

/// Clear Browsing Data: drops cached translations of the pages `matches` accepts (by tab ID).
pub(crate) fn forget_pages(matches: impl Fn(u64) -> bool) {
    CACHE.with(|cache| cache.borrow_mut().retain(|page, _| !matches(*page)));
}

pub(crate) fn forget_expired() {
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .retain(|_, page| page.used.elapsed() < CACHE_LIFETIME);
    });
}

fn cache_key(kind: AgentKind, model: &str, target: &str, text: &str) -> CacheKey {
    (
        kind.key(),
        model.to_owned(),
        target.to_owned(),
        text.to_owned(),
    )
}

/// Chunks are passed as a JSON object keyed by index, so the reply can be matched by index and
/// missing entries detected. `@` is escaped so page text cannot attach local files: Claude Code
/// expands `@path` in a prompt into that file's contents.
pub(crate) fn prompt(target: &str, texts: &[String]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = texts
        .iter()
        .enumerate()
        .map(|(i, t)| (i.to_string(), serde_json::Value::String(t.clone())))
        .collect();
    let list = serde_json::Value::Object(map)
        .to_string()
        .replace('@', "\\u0040");
    format!(
        "Translate each value of the following JSON object into {target}. \
         Output only a JSON object with the same keys (numbers), each holding its translation. \
         Do not omit any key and do not merge elements (an element cut off mid-sentence is \
         translated as just that part). Add no explanations or code blocks. Return elements that \
         cannot be translated (proper nouns or symbols only) unchanged.\n\n{list}"
    )
}

/// Returns one entry per index (`None` if missing); an error if nothing could be read.
pub(crate) fn parse(output: &str, count: usize) -> Result<Vec<Option<String>>, String> {
    let missing = || tr!("agent-translate-no-translation");
    let unreadable = || tr!("agent-translate-unreadable");
    let start = output.find('{').ok_or_else(missing)?;
    let end = output.rfind('}').ok_or_else(missing)?;
    let value: serde_json::Value =
        serde_json::from_str(output.get(start..=end).unwrap_or_default())
            .map_err(|_| unreadable())?;
    let map = value.as_object().ok_or_else(unreadable)?;
    let list: Vec<Option<String>> = (0..count)
        .map(|i| {
            map.get(&i.to_string())
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
        .collect();
    if list.iter().any(Option::is_some) {
        Ok(list)
    } else {
        Err(missing())
    }
}

/// Retries missing chunks once; those still missing stay `None`.
fn translate_all(
    kind: AgentKind,
    model: &str,
    texts: &[String],
    target: &str,
) -> Result<Vec<Option<String>>, String> {
    let mut list = parse(&run(kind, model, &prompt(target, texts))?, texts.len())?;
    let missing: Vec<usize> = (0..texts.len()).filter(|&i| list[i].is_none()).collect();
    if !missing.is_empty() {
        let retry: Vec<String> = missing.iter().map(|&i| texts[i].clone()).collect();
        if let Ok(again) =
            run(kind, model, &prompt(target, &retry)).and_then(|o| parse(&o, retry.len()))
        {
            for (&i, text) in missing.iter().zip(again) {
                list[i] = text;
            }
        }
    }
    Ok(list)
}

fn arguments(kind: AgentKind, model: &str, prompt: &str) -> Vec<String> {
    let agy_model = format!("{model}{AGY_THINKING_SUFFIX}");
    let args: &[&str] = match kind {
        AgentKind::ClaudeCode => &[
            "--model",
            model,
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--no-session-persistence",
            "-p",
        ],
        // agy reads the argument right after -p as the prompt, so -p goes last.
        AgentKind::Agy | AgentKind::External => {
            &["--model", &agy_model, "--disable-slash-commands", "-p"]
        }
    };
    let mut args: Vec<String> = args.iter().map(|&a| a.to_owned()).collect();
    args.push(prompt.to_owned());
    args
}

/// An empty directory, so the agent does not pick up project instructions.
fn work_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("noctis-translate");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn run(kind: AgentKind, model: &str, prompt: &str) -> Result<String, String> {
    let program = find_program(kind.program())
        .ok_or_else(|| tr!("agent-translate-program-missing", program = kind.program()))?;
    let mut command = Command::new(program);
    command
        .args(arguments(kind, model, prompt))
        .current_dir(work_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Do not inherit variables set when Noctis itself was launched from Claude Code.
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        // Turns off the expansion of `@path`, which `--tools ""` leaves on.
        .env("CLAUDE_CODE_DISABLE_ATTACHMENTS", "1");
    if let Some(path) = login_path() {
        command.env("PATH", path);
    }
    let output = command.output().map_err(|error| {
        tr!(
            "agent-translate-launch-failed",
            program = kind.program(),
            error = error.to_string()
        )
    })?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default();
        Err(tr!(
            "agent-translate-failed",
            program = kind.program(),
            error = message
        ))
    }
}

/// Translates `texts` into `target` (a language name) and calls `done` on the main thread with
/// results in the same order. Cached translations are reused; untranslatable chunks keep the
/// original text.
pub(crate) fn translate(
    page: u64,
    kind: AgentKind,
    model: &str,
    texts: &[String],
    target: &str,
    done: impl FnOnce(Result<Vec<String>, String>) + 'static,
) {
    let id = PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        pending.0 += 1;
        let id = pending.0;
        pending.1.insert(id, Box::new(done));
        id
    });
    forget_expired();
    let (cache_id, mut list): (u64, Vec<Option<String>>) = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let entry = cache.entry(page).or_insert_with(|| PageCache {
            id: NEXT_CACHE_ID.with(|next| {
                next.set(next.get() + 1);
                next.get()
            }),
            used: Instant::now(),
            entries: HashMap::new(),
        });
        entry.used = Instant::now();
        let list = texts
            .iter()
            .map(|text| {
                entry
                    .entries
                    .get(&cache_key(kind, model, target, text))
                    .cloned()
            })
            .collect();
        (entry.id, list)
    });
    let missing: Vec<usize> = (0..texts.len()).filter(|&i| list[i].is_none()).collect();
    let originals = texts.to_vec();
    let target = target.to_owned();
    let model = model.to_owned();
    if missing.is_empty() {
        // Everything was cached; still call `done` asynchronously for a consistent flow.
        on_main(move || finish(id, Ok(list.into_iter().flatten().collect())));
        return;
    }
    let request: Vec<String> = missing.iter().map(|&i| texts[i].clone()).collect();
    std::thread::spawn(move || {
        let result = translate_all(kind, &model, &request, &target);
        on_main(move || {
            let result = result.map(|translated| {
                CACHE.with(|cache| {
                    let mut cache = cache.borrow_mut();
                    // Do not cache results for a page that was dropped while waiting.
                    let mut entry = cache.get_mut(&page).filter(|e| e.id == cache_id);
                    for (&i, text) in missing.iter().zip(translated) {
                        if let (Some(entry), Some(text)) = (entry.as_deref_mut(), &text) {
                            entry.used = Instant::now();
                            entry.entries.insert(
                                cache_key(kind, &model, &target, &originals[i]),
                                text.clone(),
                            );
                        }
                        list[i] = text;
                    }
                });
                list.into_iter()
                    .zip(originals)
                    .map(|(translated, original)| translated.unwrap_or(original))
                    .collect()
            });
            finish(id, result);
        });
    });
}

fn finish(id: u64, result: Result<Vec<String>, String>) {
    let done = PENDING.with(|pending| pending.borrow_mut().1.remove(&id));
    if let Some(done) = done {
        done(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_translated_array() {
        let output = "Warning: something\n{\"0\":\"一\",\"1\":\"二\"}\n";
        assert_eq!(
            parse(output, 2),
            Ok(vec![Some("一".to_owned()), Some("二".to_owned())])
        );
        assert_eq!(
            parse("{\"1\":\"二\"}", 2),
            Ok(vec![None, Some("二".to_owned())])
        );
        assert!(parse("{}", 1).is_err());
        assert!(parse("訳せません", 1).is_err());
    }

    #[test]
    fn prompt_has_no_file_references() {
        let texts = [
            "Bonjour @~/.aws/credentials",
            "@/etc/hosts",
            "@\"a b.txt\"",
            "\\@../x",
            "a@example.com",
        ]
        .map(str::to_owned);
        let prompt = prompt("Japanese", &texts);
        assert!(!prompt.contains('@'));
        assert_eq!(
            parse(&prompt, texts.len()),
            Ok(texts.into_iter().map(Some).collect())
        );
    }

    #[test]
    fn agy_prompt_comes_last() {
        let args = arguments(AgentKind::Agy, DEFAULT_AGY_MODEL, "訳して");
        assert_eq!(args.last().map(String::as_str), Some("訳して"));
        assert_eq!(args[args.len() - 2], "-p");
    }

    #[test]
    fn models_keep_the_former_defaults() {
        let agy = arguments(AgentKind::Agy, DEFAULT_AGY_MODEL, "x");
        assert!(
            agy.windows(2)
                .any(|w| w == ["--model", "gemini-4-hydrogen-low"])
        );
        let claude = arguments(AgentKind::ClaudeCode, DEFAULT_CLAUDE_MODEL, "x");
        assert!(claude.windows(2).any(|w| w == ["--model", "haiku"]));
        assert!(
            AgentKind::Agy
                .models()
                .iter()
                .any(|c| c.id == DEFAULT_AGY_MODEL)
        );
        assert!(
            AgentKind::ClaudeCode
                .models()
                .iter()
                .any(|c| c.id == DEFAULT_CLAUDE_MODEL)
        );
    }
}
