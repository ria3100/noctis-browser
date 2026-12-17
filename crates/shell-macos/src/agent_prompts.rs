// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! エージェントのカラムに並べる「よく使う依頼」（利用者が追加・編集・並べ替え・削除できる）。
//!
//! 1 つの依頼は、ボタンの名前・エージェントに送る文・一緒に渡すタブ（対象）・送り方を持つ。
//! すべてのスペースで共通の 1 つの一覧で、NSUserDefaults に JSON で保存する。

use std::cell::RefCell;

use objc2_foundation::{NSString, NSUserDefaults};
use serde_json::{Value, json};

/// 保存するキー（NSUserDefaults。値は JSON の配列）
const DEFAULTS_PROMPTS: &str = "AgentQuickPrompts";

/// 依頼と一緒にエージェントへ渡すタブ
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PromptTarget {
    /// 表示中のページ
    Page,
    /// 表示中のページと、もう 1 つのタブ（Split View なら組のタブ、そうでなければ選ぶ）
    PageAndOther,
    /// スペースのタブすべて
    SpaceTabs,
    /// 渡さない
    None,
}

impl PromptTarget {
    pub(crate) const ALL: [Self; 4] = [Self::Page, Self::PageAndOther, Self::SpaceTabs, Self::None];

    fn key(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::PageAndOther => "pageAndOther",
            Self::SpaceTabs => "spaceTabs",
            Self::None => "none",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Page => "表示中のページ",
            Self::PageAndOther => "表示中のページともう 1 つのタブ",
            Self::SpaceTabs => "スペースのタブすべて",
            Self::None => "なし",
        }
    }
}

/// 依頼の送り方
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PromptDelivery {
    /// すぐ送る
    Send,
    /// 入力欄に入れる（書き足してから送る）
    Insert,
}

impl PromptDelivery {
    pub(crate) const ALL: [Self; 2] = [Self::Send, Self::Insert];

    fn key(self) -> &'static str {
        match self {
            Self::Send => "send",
            Self::Insert => "insert",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Send => "すぐ送る",
            Self::Insert => "入力欄に入れる",
        }
    }
}

/// よく使う依頼 1 つ
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct QuickPrompt {
    /// ボタンに出す名前
    pub(crate) name: String,
    /// エージェントに送る文
    pub(crate) text: String,
    pub(crate) target: PromptTarget,
    pub(crate) delivery: PromptDelivery,
}

impl QuickPrompt {
    fn from_json(value: &Value) -> Option<Self> {
        let text_of = |name: &str| value.get(name).and_then(Value::as_str);
        let name = text_of("name")?.trim().to_owned();
        let text = text_of("text")?.trim().to_owned();
        if name.is_empty() {
            return None;
        }
        let target = text_of("target")
            .and_then(|key| PromptTarget::ALL.into_iter().find(|t| t.key() == key))
            .unwrap_or(PromptTarget::Page);
        let delivery = text_of("delivery")
            .and_then(|key| PromptDelivery::ALL.into_iter().find(|d| d.key() == key))
            .unwrap_or(PromptDelivery::Send);
        Some(Self {
            name,
            text,
            target,
            delivery,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "text": self.text,
            "target": self.target.key(),
            "delivery": self.delivery.key(),
        })
    }
}

/// 初めて使うときの依頼
fn default_prompts() -> Vec<QuickPrompt> {
    vec![
        QuickPrompt {
            name: "このページを要約して".into(),
            text: "このページの要点を 3〜5 行で要約してください。ページが日本語でなければ、日本語で要約してください。"
                .into(),
            target: PromptTarget::Page,
            delivery: PromptDelivery::Send,
        },
        QuickPrompt {
            name: "わかりやすく説明して".into(),
            text: "このページの内容を、前提知識がなくてもわかるように、専門用語をかみ砕いて説明してください。"
                .into(),
            target: PromptTarget::Page,
            delivery: PromptDelivery::Send,
        },
        QuickPrompt {
            name: "タブを比べて".into(),
            text: "添付した 2 つのページを比べて、共通点と違いを表にまとめてください。".into(),
            target: PromptTarget::PageAndOther,
            delivery: PromptDelivery::Send,
        },
    ]
}

/// 保存した JSON を読む（読めなければ None。読めない項目は飛ばす）
fn parse_prompts(saved: &str) -> Option<Vec<QuickPrompt>> {
    let value: Value = serde_json::from_str(saved).ok()?;
    Some(
        value
            .as_array()?
            .iter()
            .filter_map(QuickPrompt::from_json)
            .collect(),
    )
}

fn format_prompts(prompts: &[QuickPrompt]) -> String {
    Value::Array(prompts.iter().map(QuickPrompt::to_json).collect()).to_string()
}

thread_local! {
    /// 読んだ一覧（変えたら入れ直す）
    static PROMPTS: RefCell<Option<Vec<QuickPrompt>>> = const { RefCell::new(None) };
}

/// よく使う依頼の一覧（保存していなければ既定の 3 つ）
pub(crate) fn prompts() -> Vec<QuickPrompt> {
    PROMPTS.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                NSUserDefaults::standardUserDefaults()
                    .stringForKey(&NSString::from_str(DEFAULTS_PROMPTS))
                    .and_then(|saved| parse_prompts(&saved.to_string()))
                    .unwrap_or_else(default_prompts)
            })
            .clone()
    })
}

/// 一覧を保存する
pub(crate) fn save(prompts: Vec<QuickPrompt>) {
    // SAFETY: NSString を値として保存するだけ
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&format_prompts(&prompts))),
            &NSString::from_str(DEFAULTS_PROMPTS),
        );
    }
    PROMPTS.with(|cell| *cell.borrow_mut() = Some(prompts));
}

/// `index` 番目を 1 つ上（`up`）か下へ動かした一覧（端なら同じ）
pub(crate) fn moved(mut prompts: Vec<QuickPrompt>, index: usize, up: bool) -> Vec<QuickPrompt> {
    let other = if up {
        index.checked_sub(1)
    } else {
        Some(index + 1)
    };
    if let Some(other) = other.filter(|o| *o < prompts.len())
        && index < prompts.len()
    {
        prompts.swap(index, other);
    }
    prompts
}

#[cfg(test)]
mod tests {
    use super::{
        PromptDelivery, PromptTarget, QuickPrompt, default_prompts, format_prompts, moved,
        parse_prompts,
    };

    #[test]
    fn round_trips_prompts() {
        let prompts = default_prompts();
        assert_eq!(parse_prompts(&format_prompts(&prompts)), Some(prompts));
    }

    #[test]
    fn skips_broken_entries() {
        let saved = r#"[{"name":"A","text":"a","target":"spaceTabs","delivery":"insert"},
            {"name":"","text":"x"},{"text":"no name"},{"name":"B","text":"b","target":"?"}]"#;
        assert_eq!(
            parse_prompts(saved),
            Some(vec![
                QuickPrompt {
                    name: "A".into(),
                    text: "a".into(),
                    target: PromptTarget::SpaceTabs,
                    delivery: PromptDelivery::Insert,
                },
                QuickPrompt {
                    name: "B".into(),
                    text: "b".into(),
                    target: PromptTarget::Page,
                    delivery: PromptDelivery::Send,
                },
            ])
        );
        assert_eq!(parse_prompts("not json"), None);
    }

    #[test]
    fn moves_within_bounds() {
        let names = |p: &[QuickPrompt]| p.iter().map(|q| q.name.clone()).collect::<Vec<_>>();
        let prompts = default_prompts();
        let first = names(&prompts);
        assert_eq!(names(&moved(prompts.clone(), 0, true)), first);
        assert_eq!(names(&moved(prompts.clone(), 2, false)), first);
        let swapped = moved(prompts, 0, false);
        assert_eq!(swapped[0].name, first[1]);
        assert_eq!(swapped[1].name, first[0]);
    }
}
