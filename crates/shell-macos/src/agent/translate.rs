// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! エージェント（Claude Code・agy）に頼むページの翻訳。
//!
//! 文字のかたまりを JSON の配列にして、軽いモデル（Claude Code は Haiku、agy は Gemini 4 Hydrogen Low）に
//! 1 回ずつの実行（`-p`）で訳してもらい、同じ数の JSON の配列で受け取る。道具・MCP・設定ファイルは読ませず、
//! 空の作業用フォルダで動かす（プロジェクトの指示などを読み込まないため）。
//!
//! 訳文はアプリを動かしている間だけメモリに覚え、同じ文はエージェントに送らない
//! （翻訳 → 原文 → 翻訳と切り替えても、トークンを使わないように）。

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use noctis_agent::adapter::AgentKind;

use super::on_main;
use super::process::{find_program, login_path};

/// 翻訳に使うモデル
const CLAUDE_MODEL: &str = "haiku";
const AGY_MODEL: &str = "gemini-4-hydrogen-low";

/// 1 回に頼む文字のかたまりの数と、合計の文字数の上限
pub(crate) const MAX_TEXTS: usize = 40;
pub(crate) const MAX_CHARS: usize = 6000;

/// 覚えておく訳文の数の上限（超えたら全部忘れる）
const CACHE_LIMIT: usize = 50_000;

type Done = Box<dyn FnOnce(Result<Vec<String>, String>)>;

thread_local! {
    /// 返事を待っている翻訳（番号ごと。メインスレッドだけで使う）
    static PENDING: RefCell<(u64, HashMap<u64, Done>)> = RefCell::new((0, HashMap::new()));
    /// 覚えている訳文（鍵はエージェント・訳す先の言語・原文。メインスレッドだけで使う）
    static CACHE: RefCell<HashMap<CacheKey, String>> = RefCell::new(HashMap::new());
}

type CacheKey = (&'static str, String, String);

fn cache_key(kind: AgentKind, target: &str, text: &str) -> CacheKey {
    (kind.key(), target.to_owned(), text.to_owned())
}

/// 頼む文章（訳す先の言語の名前と、訳す文字のかたまり）。番号を鍵にした JSON のオブジェクトで渡す
/// （返事を番号で照らし合わせ、抜けた文を見つけられるように）
pub(crate) fn prompt(target: &str, texts: &[String]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = texts
        .iter()
        .enumerate()
        .map(|(i, t)| (i.to_string(), serde_json::Value::String(t.clone())))
        .collect();
    let list = serde_json::Value::Object(map).to_string();
    format!(
        "次の JSON オブジェクトの各値を{target}に翻訳してください。\
         出力は、同じ鍵（番号）に訳文を入れた JSON オブジェクトだけにしてください。\
         鍵は 1 つも省かず、要素どうしをまとめないでください（文の途中で切れている要素も、その部分だけを訳します）。\
         説明やコードブロックは付けないでください。訳せない要素（固有名詞や記号だけのもの）はそのまま返してください。\n\n{list}"
    )
}

/// 返事から訳文を読む（番号ごと。返事になかった番号は None）。何も読めなければエラー
pub(crate) fn parse(output: &str, count: usize) -> Result<Vec<Option<String>>, String> {
    let start = output.find('{').ok_or("返事に訳文がありません")?;
    let end = output.rfind('}').ok_or("返事に訳文がありません")?;
    let value: serde_json::Value =
        serde_json::from_str(output.get(start..=end).unwrap_or_default())
            .map_err(|_| "返事を読めません".to_owned())?;
    let map = value.as_object().ok_or("返事を読めません")?;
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
        Err("返事に訳文がありません".to_owned())
    }
}

/// texts を訳す。抜けた文はもう一度だけ頼む（それでも抜けたものは None）
fn translate_all(
    kind: AgentKind,
    texts: &[String],
    target: &str,
) -> Result<Vec<Option<String>>, String> {
    let mut list = parse(&run(kind, &prompt(target, texts))?, texts.len())?;
    let missing: Vec<usize> = (0..texts.len()).filter(|&i| list[i].is_none()).collect();
    if !missing.is_empty() {
        let retry: Vec<String> = missing.iter().map(|&i| texts[i].clone()).collect();
        if let Ok(again) = run(kind, &prompt(target, &retry)).and_then(|o| parse(&o, retry.len())) {
            for (&i, text) in missing.iter().zip(again) {
                list[i] = text;
            }
        }
    }
    Ok(list)
}

/// 起動の引数
fn arguments(kind: AgentKind, prompt: &str) -> Vec<String> {
    let args: &[&str] = match kind {
        AgentKind::ClaudeCode => &[
            "--model",
            CLAUDE_MODEL,
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--no-session-persistence",
            "-p",
        ],
        // agy は -p の直後を頼む文章として読むので、-p は最後に置く
        AgentKind::Agy | AgentKind::External => {
            &["--model", AGY_MODEL, "--disable-slash-commands", "-p"]
        }
    };
    let mut args: Vec<String> = args.iter().map(|&a| a.to_owned()).collect();
    args.push(prompt.to_owned());
    args
}

/// 空の作業用フォルダ（エージェントがプロジェクトの指示を読まないように）
fn work_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("noctis-translate");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// エージェントを 1 回動かして、標準出力を返す
fn run(kind: AgentKind, prompt: &str) -> Result<String, String> {
    let program = find_program(kind.program())
        .ok_or_else(|| format!("{} が見つかりません", kind.program()))?;
    let mut command = Command::new(program);
    command
        .args(arguments(kind, prompt))
        .current_dir(work_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // noctis を Claude Code の中から起動したときの変数を引き継がない
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT");
    if let Some(path) = login_path() {
        command.env("PATH", path);
    }
    let output = command
        .output()
        .map_err(|error| format!("{} を起動できません: {error}", kind.program()))?;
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
        Err(format!("{} が失敗しました: {message}", kind.program()))
    }
}

/// texts を target（言語の名前）に訳す。終わったら done をメインスレッドで呼ぶ（訳文は texts と同じ順）。
/// 覚えている訳文はそのまま使い、残りだけをエージェントに頼む。訳せなかった文は原文のままにする
pub(crate) fn translate(
    kind: AgentKind,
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
    let mut list: Vec<Option<String>> = CACHE.with(|cache| {
        let cache = cache.borrow();
        texts
            .iter()
            .map(|text| cache.get(&cache_key(kind, target, text)).cloned())
            .collect()
    });
    let missing: Vec<usize> = (0..texts.len()).filter(|&i| list[i].is_none()).collect();
    let originals = texts.to_vec();
    let target = target.to_owned();
    if missing.is_empty() {
        // すべて覚えていた。呼び出し側の流れをそろえるため、done は後で呼ぶ
        on_main(move || finish(id, Ok(list.into_iter().flatten().collect())));
        return;
    }
    let request: Vec<String> = missing.iter().map(|&i| texts[i].clone()).collect();
    std::thread::spawn(move || {
        let result = translate_all(kind, &request, &target);
        on_main(move || {
            let result = result.map(|translated| {
                CACHE.with(|cache| {
                    let mut cache = cache.borrow_mut();
                    if cache.len() > CACHE_LIMIT {
                        cache.clear();
                    }
                    for (&i, text) in missing.iter().zip(translated) {
                        if let Some(text) = &text {
                            cache.insert(cache_key(kind, &target, &originals[i]), text.clone());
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

/// 待っていた done を呼ぶ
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
        // 抜けた番号は None
        assert_eq!(
            parse("{\"1\":\"二\"}", 2),
            Ok(vec![None, Some("二".to_owned())])
        );
        assert!(parse("{}", 1).is_err());
        assert!(parse("訳せません", 1).is_err());
    }

    #[test]
    fn agy_prompt_comes_last() {
        let args = arguments(AgentKind::Agy, "訳して");
        assert_eq!(args.last().map(String::as_str), Some("訳して"));
        assert_eq!(args[args.len() - 2], "-p");
    }
}
