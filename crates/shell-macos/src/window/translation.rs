// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Page translation: collects page text, translates it with on-device macOS Translation, and
//! replaces it. Bilingual mode adds each paragraph's translation below the original.
//! If an agent (Claude Code, agy) is selected in "Translation" settings, a light model translates
//! instead, except in private windows, where text never leaves the device.
//!
//! Once the user translates a page, the tab keeps translating the pages it moves to (loads and
//! same-document URL changes) until the user shows the original or a translation fails.
//!
//! Scripts run in a dedicated WKContentWorld hidden from page scripts; the DOM is shared, so
//! replacements show up in the page.

use std::cell::{Cell, OnceCell};
use std::ops::Range;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAlert, NSAlertStyle};
use objc2_foundation::{NSError, NSString, NSTimer};
use objc2_web_kit::{WKContentWorld, WKWebView};

use crate::cocoa::WebViewExt;
use crate::find_bar::js_string;
use crate::translate::{self, TranslateError};
use crate::window::{TabId, WindowController};

/// Also the name shown in Web Inspector.
const CONTENT_WORLD: &str = "Noctis Translation";

thread_local! {
    static WORLD: OnceCell<Retained<WKContentWorld>> = const { OnceCell::new() };
}

/// Text chunks per request. macOS Translation takes about 0.5 s per item, so results are
/// applied incrementally.
const CHUNK: usize = 10;

const AGENT_PARALLEL: usize = 3;

const DETECT_SAMPLE_CHARS: usize = 4000;

/// Wait after a same-document URL change, so the new content can render first.
const SAME_DOCUMENT_DELAY: f64 = 1.0;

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
            Self::Replace => crate::scripts::TRANSLATION_COLLECT,
            Self::Bilingual => crate::scripts::TRANSLATION_BILINGUAL,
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

/// Per-tab choice to keep translating, separate from the state of the current page.
#[derive(Default)]
pub(crate) struct Follow {
    /// `Some` while the tab keeps translating.
    mode: Option<Mode>,
    /// The page (without fragment) last translated, to spot same-document URL changes.
    page: String,
}

/// Who started a translation: automatic runs skip pages silently instead of showing alerts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    User,
    Follow,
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
        self.toggle_translation_in(tab, Mode::Replace);
    }

    pub(crate) fn toggle_bilingual_translation(&self) {
        let Some(tab) = self.ivars().active_tab.get() else {
            return;
        };
        self.toggle_translation_in(tab, Mode::Bilingual);
    }

    fn toggle_translation_in(&self, tab: TabId, mode: Mode) {
        if self.shown_translation(tab) == Translation::Original {
            self.set_follow_mode(tab, Some(mode));
            self.translate_page(tab, mode, Start::User);
        } else {
            self.show_original(tab);
        }
    }

    /// As shown on the button and in menus: a tab that keeps translating counts as translated
    /// even when its current page was skipped (already in the target language, no text).
    pub(crate) fn active_translation(&self) -> Translation {
        self.ivars()
            .active_tab
            .get()
            .map_or_default(|tab| self.shown_translation(tab))
    }

    fn shown_translation(&self, tab: TabId) -> Translation {
        match self.translation_of(tab) {
            Translation::Original if self.follow_mode(tab).is_some() => Translation::Translated,
            state => state,
        }
    }

    fn follow_mode(&self, tab: TabId) -> Option<Mode> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == tab)
            .and_then(|t| t.translation_follow.mode)
    }

    fn set_follow_mode(&self, tab: TabId, mode: Option<Mode>) {
        if let Some(t) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == tab)
        {
            t.translation_follow.mode = mode;
        }
    }

    fn translated_page(&self, tab: TabId) -> Option<String> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == tab)
            .map(|t| t.translation_follow.page.clone())
    }

    fn set_translated_page(&self, tab: TabId, page: String) {
        if let Some(t) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == tab)
        {
            t.translation_follow.page = page;
        }
    }

    /// Called when a navigation commits.
    pub(super) fn forget_translated_page(&self, tab: TabId) {
        self.set_translated_page(tab, String::new());
    }

    /// Called when a page finishes loading: translates it if the tab keeps translating.
    pub(super) fn continue_translation(&self, tab: TabId) {
        if let Some(mode) = self.follow_mode(tab) {
            self.translate_page(tab, mode, Start::Follow);
        }
    }

    /// Translates the new content after a same-document URL change (pushState and the like);
    /// fragment-only changes and changes during a load are left alone.
    pub(super) fn page_url_changed_for_translation(&self, tab: TabId, web_view: &WKWebView) {
        if self.follow_mode(tab).is_none() || web_view.is_loading() {
            return;
        }
        let page = page_without_fragment(web_view);
        if self.translated_page(tab).is_none_or(|p| p == page) {
            return;
        }
        let this = self.retain();
        after(SAME_DOCUMENT_DELAY, move || {
            let Some(web_view) = this.web_view_of(tab) else {
                return;
            };
            // Only the latest change goes ahead.
            if web_view.is_loading()
                || page_without_fragment(&web_view) != page
                || this.translated_page(tab).is_none_or(|p| p == page)
            {
                return;
            }
            if let Some(mode) = this.follow_mode(tab) {
                this.translate_page(tab, mode, Start::Follow);
            }
        });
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

    pub(super) fn web_view_of(&self, tab: TabId) -> Option<Retained<WKWebView>> {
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

    fn translate_page(&self, tab: TabId, mode: Mode, start: Start) {
        let Some(web_view) = self.web_view_of(tab) else {
            return;
        };
        self.set_translated_page(tab, page_without_fragment(&web_view));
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
            this.start_translation(tab, generation, texts, &paragraphs, mode, start);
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
        start: Start,
    ) {
        if self.translation_of(tab) != Translation::Translating(generation) {
            return;
        }
        let target = translate::preferred_language();
        let detected = if texts.is_empty() {
            None
        } else {
            translate::detect_language(&sample_text(&texts))
        };
        let skipped = match &detected {
            _ if texts.is_empty() => Some(tr!("pages-translation-no-text")),
            None => Some(tr!("pages-translation-unknown-language")),
            Some(source) if translate::same_language(source, &target) => {
                let name = translate::language_name(&target);
                Some(tr!(
                    "pages-translation-already-in-language",
                    language = name
                ))
            }
            Some(_) => None,
        };
        let Some(source) = detected.filter(|_| skipped.is_none()) else {
            // Automatic runs leave the page as is and keep translating the next one; content
            // translated earlier on this document (same-document changes) stays shown.
            self.set_translation(tab, Translation::Original);
            if start == Start::User {
                self.set_follow_mode(tab, None);
                self.show_translation_alert(&skipped.unwrap_or_default(), "");
            }
            return;
        };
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
                        this.set_follow_mode(job.tab, None);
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
        let model = super::settings::translation_model(kind);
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
                &model,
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
                            this.set_follow_mode(job.tab, None);
                            this.set_translation(job.tab, Translation::Original);
                            this.show_translation_alert(
                                &tr!("pages-translation-agent-failed", agent = kind.title()),
                                &message,
                            );
                        }
                    }
                },
            );
        }
    }

    fn show_original(&self, tab: TabId) {
        self.set_follow_mode(tab, None);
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
                &tr!("pages-translation-not-installed"),
                &tr!(
                    "pages-translation-not-installed-message",
                    source = source,
                    target = target
                ),
            ),
            TranslateError::Unsupported => self.show_translation_alert(
                &tr!(
                    "pages-translation-unsupported",
                    source = source,
                    target = target
                ),
                "",
            ),
            TranslateError::Failed(message) => {
                self.show_translation_alert(&tr!("pages-translation-failed"), message);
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

fn page_without_fragment(web_view: &WKWebView) -> String {
    let url = web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string());
    crate::reader::without_fragment(&url)
}

/// Calls `f` once on the main thread after `seconds`.
fn after(seconds: f64, f: impl FnOnce() + 'static) {
    let f = Cell::new(Some(f));
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
        if let Some(f) = f.take() {
            f();
        }
    });
    // SAFETY: The block runs once on the main run loop, which retains the non-repeating timer.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block);
    }
}

fn apply_translated(web_view: &WKWebView, mode: Mode, start: usize, translated: &[String]) {
    let list: Vec<String> = translated.iter().map(|t| js_string(t)).collect();
    let script = format!("{}({start}, [{}])", mode.apply_function(), list.join(","));
    WindowController::run_translation_script(web_view, &script, None);
}

fn parse_collected(json: &str) -> (Vec<String>, Vec<usize>) {
    let Ok(collected) = serde_json::from_str::<crate::scripts::Collected>(json) else {
        return (Vec::new(), Vec::new());
    };
    let paragraphs = collected
        .paragraphs
        .into_iter()
        .map(|p| usize::try_from(p).unwrap_or_default())
        .collect();
    (collected.texts, paragraphs)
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
