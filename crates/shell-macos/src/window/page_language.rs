// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Whether the shown page is in another language than the user's, which shows the Translate
//! button. A short sample of the page's text is read when the page finishes loading or changes
//! within the document, and its language is detected on the device; the sample is not kept.
//! Pages whose text arrives later are sampled again a few times. Only the active tab is sampled;
//! another tab is sampled when it becomes active.

use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_foundation::{NSError, NSString};
use objc2_web_kit::{WKContentWorld, WKWebView};

use super::translation::Translation;
use super::{TabId, WindowController};
use crate::cocoa::WebViewExt;
use crate::translate;

/// Fewer letters than this are too few to tell the language.
const MIN_SAMPLE_LETTERS: usize = 40;
/// Seconds to wait before sampling again when the text was too short or unclear.
const RETRY_DELAYS: [f64; 3] = [1.0, 2.0, 4.0];
/// Seconds to wait after a same-document URL change, for the new content to arrive.
const SAME_DOCUMENT_DELAY: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Language {
    /// Not known yet, or could not be told.
    #[default]
    Unknown,
    Same,
    Other,
}

/// A tab's check of its page's language.
#[derive(Default)]
pub(crate) struct Check {
    /// Bumped for every new page, so a sample taken from an earlier one is dropped.
    generation: u64,
    /// The page (without fragment) the result is for; empty until it is checked.
    page: String,
    language: Language,
    /// Samples taken for this page.
    attempts: usize,
    /// A sample is being taken or waits for a retry.
    running: bool,
}

/// Whether the Translate button shows: while translating or translated (to show the original
/// again), and otherwise only for a page known to be in another language.
pub(crate) fn shows_button(translation: Translation, language: Language) -> bool {
    match translation {
        Translation::Translating(_) | Translation::Translated => true,
        Translation::Original => language == Language::Other,
    }
}

/// The language of `sample` against `target`, or `None` when it can't be told yet: too few
/// letters, or no language detected.
fn classify(
    sample: &str,
    target: &str,
    detect: impl FnOnce(&str) -> Option<String>,
    same: impl FnOnce(&str, &str) -> bool,
) -> Option<Language> {
    let letters = sample.chars().filter(|c| c.is_alphabetic()).count();
    if letters < MIN_SAMPLE_LETTERS {
        return None;
    }
    let source = detect(sample)?;
    Some(if same(&source, target) {
        Language::Same
    } else {
        Language::Other
    })
}

/// The delay before the next sample after `attempts` unclear ones, `None` when it gives up.
fn retry_delay(attempts: usize) -> Option<f64> {
    attempts
        .checked_sub(1)
        .and_then(|index| RETRY_DELAYS.get(index).copied())
}

fn page_of(web_view: &WKWebView) -> String {
    let url = web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string());
    match url.split_once('#') {
        Some((page, _)) => page.to_owned(),
        None => url,
    }
}

impl WindowController {
    fn with_check<R>(&self, tab: TabId, f: impl FnOnce(&mut Check) -> R) -> Option<R> {
        self.ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == tab)
            .map(|t| f(&mut t.language_check))
    }

    /// The active page's language as far as it is known.
    pub(crate) fn active_page_language(&self) -> Language {
        let Some(tab) = self.active_tab() else {
            return Language::Unknown;
        };
        let page = self.web_view_of(tab).map(|web_view| page_of(&web_view));
        self.with_check(tab, |check| {
            if Some(&check.page) == page.as_ref() {
                check.language
            } else {
                Language::Unknown
            }
        })
        .unwrap_or_default()
    }

    /// Drops the result when a new page commits.
    pub(super) fn forget_page_language(&self, tab: TabId) {
        self.with_check(tab, |check| {
            *check = Check {
                generation: check.generation + 1,
                ..Check::default()
            };
        });
    }

    /// After a same-document URL change: checks the new content once it has had time to arrive.
    pub(super) fn page_url_changed_for_language(&self, tab: TabId, web_view: &WKWebView) {
        let page = page_of(web_view);
        let changed = self
            .with_check(tab, |check| !check.page.is_empty() && check.page != page)
            .unwrap_or(false);
        if !changed || web_view.is_loading() {
            return;
        }
        self.forget_page_language(tab);
        // Waits as if running, so nothing samples the old content meanwhile.
        let generation = self.with_check(tab, |check| {
            check.running = true;
            check.generation
        });
        self.refresh_translate_button();
        let this = self.retain();
        crate::cocoa::after(SAME_DOCUMENT_DELAY, move || {
            let waited = this.with_check(tab, |check| {
                let same = Some(check.generation) == generation;
                if same {
                    check.running = false;
                }
                same
            });
            if waited == Some(true) {
                this.check_page_language(tab);
            }
        });
    }

    /// Starts checking `tab`'s page unless it is not active, not the original text, already
    /// checked or being checked.
    pub(crate) fn check_page_language(&self, tab: TabId) {
        if self.active_tab() != Some(tab) || self.translation_of(tab) != Translation::Original {
            return;
        }
        let Some(web_view) = self.web_view_of(tab) else {
            return;
        };
        if web_view.is_loading() {
            return;
        }
        let page = page_of(&web_view);
        if page.is_empty() || !(page.starts_with("http://") || page.starts_with("https://")) {
            return;
        }
        let generation = self.with_check(tab, |check| {
            if check.page.is_empty() {
                check.page.clone_from(&page);
            } else if check.page != page {
                // A same-document change, which `page_url_changed_for_language` handles.
                return None;
            }
            if check.running || check.language != Language::Unknown || check.attempts > 0 {
                None
            } else {
                check.running = true;
                Some(check.generation)
            }
        });
        if let Some(Some(generation)) = generation {
            self.take_language_sample(tab, &web_view, generation);
        }
    }

    fn take_language_sample(&self, tab: TabId, web_view: &WKWebView, generation: u64) {
        let this = self.retain();
        let completion = block2::RcBlock::new(move |result: *mut AnyObject, _: *mut NSError| {
            // SAFETY: WebKit calls this on the main thread with the result or nil.
            let sample = unsafe { result.as_ref() }
                .and_then(|r| r.downcast_ref::<NSString>().map(ToString::to_string))
                .unwrap_or_default();
            this.language_sampled(tab, generation, &sample);
        });
        // The client world keeps the page's own scripts from changing what is read.
        // SAFETY: Reads a world provided by WebKit.
        let world = unsafe { WKContentWorld::defaultClientWorld(web_view.mtm()) };
        // SAFETY: Passes a string, the main frame (nil), a world and a correctly typed completion handler.
        unsafe {
            web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(crate::scripts::PAGE_TEXT_SAMPLE),
                None,
                &world,
                Some(&completion),
            );
        }
    }

    fn language_sampled(&self, tab: TabId, generation: u64, sample: &str) {
        let current = self.with_check(tab, |check| check.generation == generation);
        if current != Some(true) {
            return;
        }
        // Text translated meanwhile is not the page's language.
        if self.translation_of(tab) != Translation::Original {
            self.with_check(tab, |check| check.running = false);
            return;
        }
        let target = translate::preferred_language();
        let language = classify(
            sample,
            &target,
            translate::detect_language,
            translate::same_language,
        );
        let attempts = self
            .with_check(tab, |check| {
                check.attempts += 1;
                check.running = false;
                if let Some(language) = language {
                    check.language = language;
                }
                check.attempts
            })
            .unwrap_or_default();
        if language.is_some() {
            if self.active_tab() == Some(tab) {
                self.refresh_translate_button();
            }
            return;
        }
        let Some(delay) = retry_delay(attempts) else {
            return;
        };
        self.with_check(tab, |check| check.running = true);
        let this = self.retain();
        crate::cocoa::after(delay, move || {
            let still = this.with_check(tab, |check| check.generation == generation);
            if still != Some(true) {
                return;
            }
            let web_view = this.web_view_of(tab);
            match web_view.filter(|_| this.active_tab() == Some(tab)) {
                Some(web_view) => this.take_language_sample(tab, &web_view, generation),
                // Picked up again when the tab becomes active.
                None => {
                    this.with_check(tab, |check| {
                        check.running = false;
                        check.attempts = 0;
                    });
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, Translation, classify, retry_delay, shows_button};

    const ENGLISH: &str = "The quick brown fox jumps over the lazy dog near the riverbank.";
    const JAPANESE: &str = "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。何でも薄暗いじめじめした所で泣いていた事だけは記憶している。";

    fn detect(text: &str) -> Option<String> {
        if text.contains("fox") {
            Some("en".into())
        } else if text.contains('猫') {
            Some("ja".into())
        } else {
            None
        }
    }

    fn same(a: &str, b: &str) -> bool {
        a.split('-').next() == b.split('-').next()
    }

    #[test]
    fn tells_the_same_and_another_language() {
        assert_eq!(
            classify(ENGLISH, "en-US", detect, same),
            Some(Language::Same)
        );
        assert_eq!(
            classify(JAPANESE, "en-US", detect, same),
            Some(Language::Other)
        );
        assert_eq!(classify(JAPANESE, "ja", detect, same), Some(Language::Same));
    }

    #[test]
    fn too_little_text_or_no_language_waits() {
        assert_eq!(classify("", "en", detect, same), None);
        assert_eq!(classify("Menu Home 2024 © 12:00", "en", detect, same), None);
        let unclear = "Lorem ipsum dolor sit amet consectetur adipiscing elit sed do";
        assert_eq!(classify(unclear, "en", detect, same), None);
    }

    #[test]
    fn retries_a_few_times_then_gives_up() {
        assert_eq!(retry_delay(0), None);
        assert_eq!(retry_delay(1), Some(1.0));
        assert_eq!(retry_delay(3), Some(4.0));
        assert_eq!(retry_delay(4), None);
    }

    #[test]
    fn the_button_shows_for_another_language_and_while_translated() {
        assert!(!shows_button(Translation::Original, Language::Unknown));
        assert!(!shows_button(Translation::Original, Language::Same));
        assert!(shows_button(Translation::Original, Language::Other));
        // Translated text is never checked, and the button stays to show the original.
        assert!(shows_button(Translation::Translated, Language::Same));
        assert!(shows_button(Translation::Translating(1), Language::Unknown));
    }
}
