// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Page translation: collects page text, translates it with on-device macOS Translation, and
//! replaces it. Bilingual mode adds each paragraph's translation below the original.
//! If an agent (Claude Code, agy) is selected in "Translation" settings, a light model translates
//! instead, except in private windows, where text never leaves the device.
//!
//! Scripts run in a dedicated WKContentWorld hidden from page scripts; the DOM is shared, so
//! replacements show up in the page.

use std::cell::{Cell, OnceCell};
use std::ops::Range;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAlert, NSAlertStyle};
use objc2_foundation::{NSError, NSString};
use objc2_web_kit::{WKContentWorld, WKWebView};

use crate::find_bar::js_string;
use crate::translate::{self, TranslateError};
use crate::window::{TabId, WindowController};

/// Also the name shown in Web Inspector.
const CONTENT_WORLD: &str = "noctis 翻訳";

thread_local! {
    static WORLD: OnceCell<Retained<WKContentWorld>> = const { OnceCell::new() };
}

/// Text chunks per request. macOS Translation takes about 0.5 s per item, so results are
/// applied incrementally.
const CHUNK: usize = 10;

const AGENT_PARALLEL: usize = 3;

const DETECT_SAMPLE_CHARS: usize = 4000;

/// Collects text to translate and remembers the text nodes for apply and restore.
const COLLECT_SCRIPT: &str = r#"(() => {
  const state = globalThis.noctisTranslation ??= {
    nodes: [],
    originals: new Map(),
    apply(start, texts) {
      texts.forEach((text, i) => {
        const node = this.nodes[start + i];
        if (!node || !node.isConnected) return;
        if (!this.originals.has(node)) this.originals.set(node, node.data);
        // Keep leading and trailing whitespace.
        const [, lead, trail] = node.data.match(/^(\s*)[\s\S]*?(\s*)$/);
        node.data = lead + text + trail;
      });
    },
    restore() {
      for (const [node, text] of this.originals) node.data = text;
      this.originals.clear();
      this.nodes = [];
    },
  };
  // Elements not translated (code, inputs, translate="no", etc.).
  const skip = 'script, style, noscript, template, textarea, code, pre, kbd, samp, var, svg, math, '
    + '[translate="no"], .notranslate, [contenteditable]:not([contenteditable="false"])';
  const walker = document.createTreeWalker(document.body ?? document.documentElement, NodeFilter.SHOW_TEXT, {
    acceptNode: (node) => !/\p{L}/u.test(node.data) || state.originals.has(node) || node.parentElement?.closest(skip)
      ? NodeFilter.FILTER_REJECT
      : NodeFilter.FILTER_ACCEPT,
  });
  state.nodes = [];
  const texts = [];
  // Paragraph index per text node: the nearest ancestor outside inline elements such as bold or links.
  const paragraphs = [];
  const blockIds = new Map();
  const blockOf = (node) => {
    let element = node.parentElement;
    while (element && element.parentElement && getComputedStyle(element).display.startsWith('inline')) {
      element = element.parentElement;
    }
    if (!blockIds.has(element)) blockIds.set(element, blockIds.size);
    return blockIds.get(element);
  };
  while (walker.nextNode()) {
    state.nodes.push(walker.currentNode);
    texts.push(walker.currentNode.data.trim().replace(/\s+/g, ' '));
    paragraphs.push(blockOf(walker.currentNode));
  }
  return JSON.stringify({ texts, paragraphs });
})()"#;

/// Bilingual mode: collects paragraphs; apply adds translations below them and restore removes them.
const BILINGUAL_COLLECT_SCRIPT: &str = r#"(() => {
  const state = globalThis.noctisBilingual ??= {
    blocks: [],
    apply(start, texts) {
      texts.forEach((text, i) => {
        const block = this.blocks[start + i];
        if (!block || !block.isConnected) return;
        const line = document.createElement('noctis-translation');
        line.setAttribute('translate', 'no');
        line.style.cssText = 'display:block;margin-top:0.3em;opacity:0.72;font-size:0.95em;';
        line.textContent = text;
        block.appendChild(line);
      });
    },
    restore() {
      document.querySelectorAll('noctis-translation').forEach((line) => line.remove());
      this.blocks = [];
    },
  };
  state.restore();
  // Paragraph elements that contain no other paragraph.
  const selector = 'p, li, h1, h2, h3, h4, h5, h6, blockquote, dt, dd, td, th, figcaption, summary, caption';
  const skip = 'script, style, noscript, template, textarea, code, pre, svg, math, '
    + '[translate="no"], .notranslate, [contenteditable]:not([contenteditable="false"])';
  const texts = [];
  for (const block of (document.body ?? document.documentElement).querySelectorAll(selector)) {
    if (block.closest(skip) || block.querySelector(selector)) continue;
    const text = block.innerText.trim().replace(/\s+/g, ' ');
    if (!/\p{L}/u.test(text)) continue;
    state.blocks.push(block);
    texts.push(text);
  }
  return JSON.stringify({ texts, paragraphs: texts.map((_, i) => i) });
})()"#;

const RESTORE_SCRIPT: &str =
    "globalThis.noctisTranslation?.restore(); globalThis.noctisBilingual?.restore()";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Replace,
    Bilingual,
}

impl Mode {
    fn collect_script(self) -> &'static str {
        match self {
            Self::Replace => COLLECT_SCRIPT,
            Self::Bilingual => BILINGUAL_COLLECT_SCRIPT,
        }
    }

    fn apply_function(self) -> &'static str {
        match self {
            Self::Replace => "globalThis.noctisTranslation?.apply",
            Self::Bilingual => "globalThis.noctisBilingual?.apply",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Translation {
    #[default]
    Original,
    /// The number identifies the run; results are discarded if the page changes mid-run.
    Translating(u64),
    Translated,
}

struct Job {
    tab: TabId,
    generation: u64,
    texts: Vec<String>,
    source: String,
    target: String,
    mode: Mode,
    ranges: Vec<Range<usize>>,
    /// Next range index, requests in flight, and translated chunk count.
    next: Cell<usize>,
    in_flight: Cell<usize>,
    finished: Cell<usize>,
}

impl WindowController {
    pub(crate) fn toggle_translation(&self) {
        let Some(tab) = self.ivars().active_tab.get() else {
            return;
        };
        match self.translation_of(tab) {
            Translation::Original => self.translate_page(tab, Mode::Replace),
            Translation::Translating(_) | Translation::Translated => self.show_original(tab),
        }
    }

    pub(crate) fn toggle_bilingual_translation(&self) {
        let Some(tab) = self.ivars().active_tab.get() else {
            return;
        };
        match self.translation_of(tab) {
            Translation::Original => self.translate_page(tab, Mode::Bilingual),
            Translation::Translating(_) | Translation::Translated => self.show_original(tab),
        }
    }

    pub(crate) fn active_translation(&self) -> Translation {
        self.ivars()
            .active_tab
            .get()
            .map_or_default(|tab| self.translation_of(tab))
    }

    fn translation_of(&self, tab: TabId) -> Translation {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == tab)
            .map_or_default(|t| t.translation)
    }

    pub(crate) fn set_translation(&self, tab: TabId, translation: Translation) {
        if let Some(t) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == tab)
        {
            t.translation = translation;
        }
        self.refresh_translate_button();
    }

    fn web_view_of(&self, tab: TabId) -> Option<Retained<WKWebView>> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == tab)
            .map(|t| t.web_view.clone())
    }

    fn run_translation_script(
        web_view: &WKWebView,
        script: &str,
        completion: Option<&block2::DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>,
    ) {
        // Keep the world alive: a new world would lose the remembered text nodes.
        let world = WORLD.with(|world| {
            world
                .get_or_init(|| {
                    // SAFETY: Only passes a name string.
                    unsafe {
                        WKContentWorld::worldWithName(
                            &NSString::from_str(CONTENT_WORLD),
                            web_view.mtm(),
                        )
                    }
                })
                .clone()
        });
        // SAFETY: Passes a string, the main frame (nil), a world and a correctly typed completion handler.
        unsafe {
            web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(script),
                None,
                &world,
                completion,
            );
        }
    }

    fn translate_page(&self, tab: TabId, mode: Mode) {
        let Some(web_view) = self.web_view_of(tab) else {
            return;
        };
        let generation = self.ivars().translation_generation.get() + 1;
        self.ivars().translation_generation.set(generation);
        self.set_translation(tab, Translation::Translating(generation));
        let this = self.retain();
        let collected = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit calls this on the main thread with a string array (or nil).
            let json = unsafe { result.as_ref() }
                .and_then(|r| r.downcast_ref::<NSString>())
                .map_or_default(ToString::to_string);
            let (texts, paragraphs) = parse_collected(&json);
            this.start_translation(tab, generation, texts, &paragraphs, mode);
        });
        Self::run_translation_script(&web_view, mode.collect_script(), Some(&collected));
    }

    fn start_translation(
        &self,
        tab: TabId,
        generation: u64,
        texts: Vec<String>,
        paragraphs: &[usize],
        mode: Mode,
    ) {
        if self.translation_of(tab) != Translation::Translating(generation) {
            return;
        }
        if texts.is_empty() {
            self.set_translation(tab, Translation::Original);
            self.show_translation_alert("翻訳する文章がありません", "");
            return;
        }
        let sample = sample_text(&texts);
        let Some(source) = translate::detect_language(&sample) else {
            self.set_translation(tab, Translation::Original);
            self.show_translation_alert("ページの言語を判別できません", "");
            return;
        };
        let target = translate::preferred_language();
        if translate::same_language(&source, &target) {
            self.set_translation(tab, Translation::Original);
            let name = translate::language_name(&target);
            self.show_translation_alert(&format!("このページはすでに{name}です"), "");
            return;
        }
        // Private windows never send text off the device.
        let agent = if self.is_private() {
            None
        } else {
            crate::window::settings::translation_engine().agent()
        };
        let job = Rc::new(Job {
            tab,
            generation,
            ranges: agent_ranges(&texts, paragraphs),
            texts,
            source,
            target,
            mode,
            next: Cell::new(0),
            in_flight: Cell::new(0),
            finished: Cell::new(0),
        });
        match agent {
            Some(kind) => self.request_agent_chunks(&job, kind),
            None => self.translate_chunk(&job, 0),
        }
    }

    fn translate_chunk(&self, job: &Rc<Job>, start: usize) {
        let end = (start + CHUNK).min(job.texts.len());
        let this = self.retain();
        let next = Rc::clone(job);
        translate::translate(
            &job.texts[start..end],
            &job.source,
            &job.target,
            move |result| {
                let job = next;
                if this.translation_of(job.tab) != Translation::Translating(job.generation) {
                    return;
                }
                let Some(web_view) = this.web_view_of(job.tab) else {
                    return;
                };
                match result {
                    Ok(translated) => {
                        apply_translated(&web_view, job.mode, start, &translated);
                        if end < job.texts.len() {
                            this.translate_chunk(&job, end);
                        } else {
                            this.set_translation(job.tab, Translation::Translated);
                        }
                    }
                    Err(error) => {
                        // Also restore what was already translated.
                        Self::run_translation_script(&web_view, RESTORE_SCRIPT, None);
                        this.set_translation(job.tab, Translation::Original);
                        this.show_translate_error(&error, &job.source, &job.target);
                    }
                }
            },
        );
    }

    /// Requests untried ranges from the agent, up to `AGENT_PARALLEL` at a time.
    fn request_agent_chunks(&self, job: &Rc<Job>, kind: noctis_agent::adapter::AgentKind) {
        let target_name = translate::language_name(&job.target);
        while job.in_flight.get() < AGENT_PARALLEL && job.next.get() < job.ranges.len() {
            let range = job.ranges[job.next.get()].clone();
            job.next.set(job.next.get() + 1);
            job.in_flight.set(job.in_flight.get() + 1);
            let this = self.retain();
            let next = Rc::clone(job);
            let start = range.start;
            let count = range.len();
            crate::agent::translate::translate(
                job.tab.raw(),
                kind,
                &job.texts[range],
                &target_name,
                move |result| {
                    let job = next;
                    job.in_flight.set(job.in_flight.get() - 1);
                    if this.translation_of(job.tab) != Translation::Translating(job.generation) {
                        return;
                    }
                    let Some(web_view) = this.web_view_of(job.tab) else {
                        return;
                    };
                    match result {
                        Ok(translated) => {
                            apply_translated(&web_view, job.mode, start, &translated);
                            job.finished.set(job.finished.get() + count);
                            if job.finished.get() >= job.texts.len() {
                                this.set_translation(job.tab, Translation::Translated);
                            } else {
                                this.request_agent_chunks(&job, kind);
                            }
                        }
                        Err(message) => {
                            // Also restore what was already translated; pending replies are discarded since the state changed.
                            Self::run_translation_script(&web_view, RESTORE_SCRIPT, None);
                            this.set_translation(job.tab, Translation::Original);
                            this.show_translation_alert(
                                &format!("{} でページを翻訳できませんでした", kind.title()),
                                &message,
                            );
                        }
                    }
                },
            );
        }
    }

    fn show_original(&self, tab: TabId) {
        self.set_translation(tab, Translation::Original);
        if let Some(web_view) = self.web_view_of(tab) {
            Self::run_translation_script(&web_view, RESTORE_SCRIPT, None);
        }
    }

    fn show_translate_error(&self, error: &TranslateError, source: &str, target: &str) {
        let (source, target) = (
            translate::language_name(source),
            translate::language_name(target),
        );
        match error {
            TranslateError::NotInstalled => self.show_translation_alert(
                "翻訳に使う言語のデータがありません",
                &format!(
                    "システム設定の「一般」>「言語と地域」>「翻訳言語…」で、{source}と{target}をダウンロードしてください。"
                ),
            ),
            TranslateError::Unsupported => self.show_translation_alert(
                &format!("{source}から{target}へは翻訳できません"),
                "",
            ),
            TranslateError::Failed(message) => {
                self.show_translation_alert("ページを翻訳できませんでした", message);
            }
        }
    }

    fn show_translation_alert(&self, title: &str, message: &str) {
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        self.present_alert_sheet(&alert, |_| {});
    }
}

fn apply_translated(web_view: &WKWebView, mode: Mode, start: usize, translated: &[String]) {
    let list: Vec<String> = translated.iter().map(|t| js_string(t)).collect();
    let script = format!("{}({start}, [{}])", mode.apply_function(), list.join(","));
    WindowController::run_translation_script(web_view, &script, None);
}

fn parse_collected(json: &str) -> (Vec<String>, Vec<usize>) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return (Vec::new(), Vec::new());
    };
    let texts: Vec<String> = value
        .get("texts")
        .and_then(serde_json::Value::as_array)
        .map_or_default(|a| {
            a.iter()
                .map(|t| t.as_str().unwrap_or_default().to_owned())
                .collect()
        });
    let paragraphs: Vec<usize> = value
        .get("paragraphs")
        .and_then(serde_json::Value::as_array)
        .map_or_default(|a| {
            a.iter()
                .map(|p| {
                    p.as_u64()
                        .and_then(|p| usize::try_from(p).ok())
                        .unwrap_or_default()
                })
                .collect()
        });
    if paragraphs.len() == texts.len() {
        (texts, paragraphs)
    } else {
        // On a count mismatch, treat each text as its own paragraph.
        let paragraphs = (0..texts.len()).collect();
        (texts, paragraphs)
    }
}

/// Per-request ranges for the agent. Splits at paragraph boundaries when count or length limits
/// are exceeded, or within a paragraph that exceeds them alone.
fn agent_ranges(texts: &[String], paragraphs: &[usize]) -> Vec<Range<usize>> {
    use crate::agent::translate::{MAX_CHARS, MAX_TEXTS};
    let lengths: Vec<usize> = texts.iter().map(|t| t.chars().count()).collect();
    let is_boundary = |i: usize| i > 0 && paragraphs.get(i) != paragraphs.get(i - 1);
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < texts.len() {
        let chars: usize = lengths[start..=index].iter().sum();
        let over = index - start >= MAX_TEXTS || chars > MAX_CHARS;
        if over && index > start {
            // Cut at the last paragraph boundary, or at the current position if none.
            let cut = (start + 1..=index)
                .rev()
                .find(|&i| is_boundary(i))
                .unwrap_or(index);
            ranges.push(start..cut);
            start = cut;
            index = cut;
            continue;
        }
        index += 1;
    }
    if start < texts.len() {
        ranges.push(start..texts.len());
    }
    ranges
}

fn sample_text(texts: &[String]) -> String {
    let mut sample = String::new();
    for text in texts {
        if sample.chars().count() >= DETECT_SAMPLE_CHARS {
            break;
        }
        sample.push_str(text);
        sample.push('\n');
    }
    sample
}

#[cfg(test)]
mod tests {
    use super::{agent_ranges, parse_collected};

    #[test]
    fn splits_by_count_and_length() {
        let texts: Vec<String> = (0..90).map(|_| "a".to_owned()).collect();
        let each: Vec<usize> = (0..90).collect();
        assert_eq!(agent_ranges(&texts, &each), vec![0..40, 40..80, 80..90]);
        let long: Vec<String> = (0..3).map(|_| "a".repeat(4000)).collect();
        assert_eq!(agent_ranges(&long, &[0, 1, 2]), vec![0..1, 1..2, 2..3]);
        assert_eq!(agent_ranges(&[], &[]), Vec::<std::ops::Range<usize>>::new());
    }

    #[test]
    fn cuts_at_paragraph_boundaries() {
        // 30 texts per paragraph (0..30 is paragraph 0, 30..60 is 1); the 40-item limit cuts at boundary 30.
        let texts: Vec<String> = (0..60).map(|_| "a".to_owned()).collect();
        let paragraphs: Vec<usize> = (0..60).map(|i| i / 30).collect();
        assert_eq!(agent_ranges(&texts, &paragraphs), vec![0..30, 30..60]);
        let one: Vec<usize> = vec![0; 50];
        assert_eq!(agent_ranges(&texts[..50], &one), vec![0..40, 40..50]);
    }

    #[test]
    fn reads_collected_json() {
        let (texts, paragraphs) = parse_collected(r#"{"texts":["a","b"],"paragraphs":[0,0]}"#);
        assert_eq!(texts, vec!["a", "b"]);
        assert_eq!(paragraphs, vec![0, 0]);
        assert_eq!(parse_collected("null").0, Vec::<String>::new());
    }
}
