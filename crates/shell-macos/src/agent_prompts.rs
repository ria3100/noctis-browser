// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! User-editable quick prompts shown in the agent column.
//!
//! One list shared by all spaces, stored as JSON in NSUserDefaults.

use std::cell::RefCell;

use objc2_foundation::NSString;
use serde_json::{Value, json};

/// NSUserDefaults key; the value is a JSON array.
const DEFAULTS_PROMPTS: &str = "AgentQuickPrompts";

/// Tabs attached to the prompt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PromptTarget {
    Page,
    /// The active page plus one more tab: the Split View partner, otherwise chosen by the user.
    PageAndOther,
    SpaceTabs,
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

    pub(crate) fn title(self) -> String {
        match self {
            Self::Page => tr!("agent-prompt-target-page"),
            Self::PageAndOther => tr!("agent-prompt-target-page-and-other"),
            Self::SpaceTabs => tr!("agent-prompt-target-space-tabs"),
            Self::None => tr!("agent-prompt-target-none"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PromptDelivery {
    Send,
    /// Put into the input field so the user can extend it before sending.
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

    pub(crate) fn title(self) -> String {
        match self {
            Self::Send => tr!("agent-prompt-delivery-send"),
            Self::Insert => tr!("agent-prompt-delivery-insert"),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct QuickPrompt {
    /// Saved with the prompt; prompts saved without one get a new one when read.
    pub(crate) id: String,
    pub(crate) name: String,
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
        let id = text_of("id")
            .filter(|id| !id.is_empty())
            .map_or_else(new_id, str::to_owned);
        Some(Self {
            id,
            name,
            text,
            target,
            delivery,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "text": self.text,
            "target": self.target.key(),
            "delivery": self.delivery.key(),
        })
    }
}

/// A new prompt ID, unique within this run and across runs.
pub(crate) fn new_id() -> String {
    thread_local! {
        static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = NEXT.with(|next| next.replace(next.get() + 1));
    format!("p{nanos:x}-{n}")
}

/// The prompts used until the user saves a list, in the UI language.
fn default_prompts() -> Vec<QuickPrompt> {
    vec![
        QuickPrompt {
            id: new_id(),
            name: tr!("agent-prompt-default-summarize-name"),
            text: tr!("agent-prompt-default-summarize-text"),
            target: PromptTarget::Page,
            delivery: PromptDelivery::Send,
        },
        QuickPrompt {
            id: new_id(),
            name: tr!("agent-prompt-default-explain-name"),
            text: tr!("agent-prompt-default-explain-text"),
            target: PromptTarget::Page,
            delivery: PromptDelivery::Send,
        },
        QuickPrompt {
            id: new_id(),
            name: tr!("agent-prompt-default-compare-name"),
            text: tr!("agent-prompt-default-compare-text"),
            target: PromptTarget::PageAndOther,
            delivery: PromptDelivery::Send,
        },
    ]
}

/// Returns `None` if the JSON is unreadable; unreadable entries are skipped.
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
    /// Cached list, replaced on save.
    static PROMPTS: RefCell<Option<Vec<QuickPrompt>>> = const { RefCell::new(None) };
}

/// Falls back to the default prompts when nothing is saved.
pub(crate) fn prompts() -> Vec<QuickPrompt> {
    PROMPTS.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                crate::defaults::store()
                    .stringForKey(&NSString::from_str(DEFAULTS_PROMPTS))
                    .and_then(|saved| parse_prompts(&saved.to_string()))
                    .unwrap_or_else(default_prompts)
            })
            .clone()
    })
}

/// Prompt `id` in the current list; `None` once it was deleted.
pub(crate) fn find(id: &str) -> Option<QuickPrompt> {
    find_in(prompts(), id)
}

fn find_in(prompts: Vec<QuickPrompt>, id: &str) -> Option<QuickPrompt> {
    prompts.into_iter().find(|p| p.id == id)
}

pub(crate) fn save(prompts: Vec<QuickPrompt>) {
    // SAFETY: Stores an NSString value.
    unsafe {
        crate::defaults::store().setObject_forKey(
            Some(&NSString::from_str(&format_prompts(&prompts))),
            &NSString::from_str(DEFAULTS_PROMPTS),
        );
    }
    PROMPTS.with(|cell| *cell.borrow_mut() = Some(prompts));
}

/// Swaps prompt `id` with its neighbour above (`up`) or below; unchanged at the ends or if
/// there is no such prompt.
pub(crate) fn moved(mut prompts: Vec<QuickPrompt>, id: &str, up: bool) -> Vec<QuickPrompt> {
    let Some(index) = prompts.iter().position(|p| p.id == id) else {
        return prompts;
    };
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
        PromptDelivery, PromptTarget, QuickPrompt, default_prompts, find_in, format_prompts, moved,
        parse_prompts,
    };

    #[test]
    fn prompts_are_found_by_id_in_the_current_list_only() {
        let prompts = default_prompts();
        let second = prompts[1].clone();
        assert_eq!(find_in(prompts.clone(), &second.id), Some(second.clone()));
        let without: Vec<_> = prompts.into_iter().filter(|p| p.id != second.id).collect();
        assert_eq!(find_in(without, &second.id), None);
        assert_eq!(
            find_in(default_prompts(), "1"),
            None,
            "a position is not an ID"
        );
    }

    #[test]
    fn round_trips_prompts() {
        let prompts = default_prompts();
        assert_eq!(parse_prompts(&format_prompts(&prompts)), Some(prompts));
    }

    #[test]
    fn skips_broken_entries() {
        let saved = r#"[{"name":"A","text":"a","target":"spaceTabs","delivery":"insert"},
            {"name":"","text":"x"},{"text":"no name"},{"name":"B","text":"b","target":"?"}]"#;
        let parsed = parse_prompts(saved).unwrap();
        let without_ids: Vec<_> = parsed
            .iter()
            .map(|p| (p.name.as_str(), p.text.as_str(), p.target, p.delivery))
            .collect();
        assert_eq!(
            without_ids,
            [
                ("A", "a", PromptTarget::SpaceTabs, PromptDelivery::Insert),
                ("B", "b", PromptTarget::Page, PromptDelivery::Send),
            ]
        );
        assert_eq!(parse_prompts("not json"), None);
    }

    #[test]
    fn prompts_keep_their_ids_and_get_one_when_saved_without() {
        let saved = r#"[{"id":"p1","name":"A","text":"a"},{"name":"B","text":"b"},{"name":"C","text":"c"}]"#;
        let parsed = parse_prompts(saved).unwrap();
        assert_eq!(parsed[0].id, "p1");
        assert_ne!(parsed[1].id, "");
        assert_ne!(parsed[1].id, parsed[2].id);
        assert_eq!(parse_prompts(&format_prompts(&parsed)), Some(parsed));
    }

    #[test]
    fn moves_within_bounds() {
        let names = |p: &[QuickPrompt]| p.iter().map(|q| q.name.clone()).collect::<Vec<_>>();
        let prompts = default_prompts();
        let first = names(&prompts);
        let id = |index: usize| prompts[index].id.clone();
        assert_eq!(names(&moved(prompts.clone(), &id(0), true)), first);
        assert_eq!(names(&moved(prompts.clone(), &id(2), false)), first);
        assert_eq!(names(&moved(prompts.clone(), "missing", false)), first);
        let swapped = moved(prompts.clone(), &id(0), false);
        assert_eq!(swapped[0].name, first[1]);
        assert_eq!(swapped[1].name, first[0]);
    }
}
