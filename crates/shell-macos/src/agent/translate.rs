// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! エージェント（Claude Code・agy）に頼むページの翻訳。
//!
//! 文字のかたまりを JSON の配列にして、軽いモデル（Claude Code は Haiku、agy は Gemini 4 Hydrogen Low）に
//! 1 回ずつの実行（`-p`）で訳してもらい、同じ数の JSON の配列で受け取る。道具・MCP・設定ファイルは読ませず、
//! 空の作業用フォルダで動かす（プロジェクトの指示などを読み込まないため）。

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

type Done = Box<dyn FnOnce(Result<Vec<String>, String>)>;

thread_local! {
    /// 返事を待っている翻訳（番号ごと。メインスレッドだけで使う）
    static PENDING: RefCell<(u64, HashMap<u64, Done>)> = RefCell::new((0, HashMap::new()));
}

/// 頼む文章（訳す先の言語の名前と、訳す文字のかたまり）
pub(crate) fn prompt(target: &str, texts: &[String]) -> String {
    let list = serde_json::to_string(texts).unwrap_or_else(|_| "[]".to_owned());
    format!(
        "次の JSON 配列の各要素を{target}に翻訳してください。\
         出力は、訳文を同じ順序・同じ要素数で並べた JSON 配列だけにしてください。\
         説明やコードブロックは付けないでください。訳せない要素（固有名詞や記号だけのもの）はそのまま返してください。\n\n{list}"
    )
}

/// 返事から訳文の配列を読む（数が合わなければエラー）
pub(crate) fn parse(output: &str, count: usize) -> Result<Vec<String>, String> {
    let start = output.find('[').ok_or("返事に訳文がありません")?;
    let end = output.rfind(']').ok_or("返事に訳文がありません")?;
    let list: Vec<String> = serde_json::from_str(output.get(start..=end).unwrap_or_default())
        .map_err(|_| "返事を読めません".to_owned())?;
    if list.len() == count {
        Ok(list)
    } else {
        Err(format!(
            "訳文の数が合いません（{count} 件のうち {} 件）",
            list.len()
        ))
    }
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

/// texts を target（言語の名前）に訳す。終わったら done をメインスレッドで呼ぶ（訳文は texts と同じ順）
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
    let prompt = prompt(target, texts);
    let count = texts.len();
    std::thread::spawn(move || {
        let result = run(kind, &prompt).and_then(|output| parse(&output, count));
        on_main(move || {
            let done = PENDING.with(|pending| pending.borrow_mut().1.remove(&id));
            if let Some(done) = done {
                done(result);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_translated_array() {
        let output = "Warning: something\n[\"一\",\"二\"]\n";
        assert_eq!(parse(output, 2), Ok(vec!["一".to_owned(), "二".to_owned()]));
        assert!(parse("[\"一\"]", 2).is_err());
        assert!(parse("訳せません", 1).is_err());
    }

    #[test]
    fn agy_prompt_comes_last() {
        let args = arguments(AgentKind::Agy, "訳して");
        assert_eq!(args.last().map(String::as_str), Some("訳して"));
        assert_eq!(args[args.len() - 2], "-p");
    }
}
