// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! UI strings. Each language has Fluent catalogs in `locales/<language>/*.ftl`, embedded at build
//! time; English is the source and the fallback for missing messages. Look strings up with
//! `tr!`. The language is resolved once from the app's localizations (which follow
//! `AppleLanguages`), so a change applies after a restart.

use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use objc2::rc::Retained;
use objc2_foundation::{NSBundle, NSLocale, NSString};

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

pub(crate) const SOURCE_LANGUAGE: &str = "en";

/// Supported languages: the `.lproj` / `AppleLanguages` code and the language's own name.
pub(crate) const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ja", "日本語"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant", "繁體中文"),
    ("ko", "한국어"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt-BR", "Português (Brasil)"),
];

const APPLE_LANGUAGES: &str = "AppleLanguages";

static BUNDLE: OnceLock<FluentBundle<FluentResource>> = OnceLock::new();

/// Looks up a UI string by key, with optional named arguments (`name = value`).
macro_rules! tr {
    ($key:literal) => {
        $crate::i18n::text($key, None)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {{
        let mut args = fluent_bundle::FluentArgs::new();
        $(args.set(stringify!($name), $value);)+
        $crate::i18n::text($key, Some(&args))
    }};
}

/// The UI language, one of [`LANGUAGES`].
pub(crate) fn language() -> &'static str {
    static LANGUAGE: OnceLock<&'static str> = OnceLock::new();
    LANGUAGE.get_or_init(|| {
        restart_needed();
        let preferred = NSBundle::mainBundle().preferredLocalizations();
        preferred
            .iter()
            .find_map(|code| supported(&code.to_string()))
            .unwrap_or(SOURCE_LANGUAGE)
    })
}

/// Maps a localization code (e.g. `zh-Hans`, `pt_BR`, `de-CH`) to a supported language.
fn supported(code: &str) -> Option<&'static str> {
    let code = code.replace('_', "-");
    let exact = LANGUAGES
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(&code));
    let base = || {
        let prefix = code.split('-').next().unwrap_or_default();
        LANGUAGES
            .iter()
            .find(|(c, _)| c.eq_ignore_ascii_case(prefix))
    };
    exact.or_else(base).map(|(c, _)| *c)
}

/// The UI language's locale, so weekday and month names match the UI.
pub(crate) fn locale() -> Retained<NSLocale> {
    NSLocale::localeWithLocaleIdentifier(&NSString::from_str(&language().replace('-', "_")))
}

pub(crate) fn text(key: &str, args: Option<&FluentArgs<'_>>) -> String {
    let bundle = BUNDLE.get_or_init(|| build(language()));
    let Some(pattern) = bundle.get_message(key).and_then(|m| m.value()) else {
        debug_assert!(false, "missing UI string: {key}");
        return key.to_owned();
    };
    let mut errors = Vec::new();
    let value = bundle.format_pattern(pattern, args, &mut errors);
    debug_assert!(errors.is_empty(), "formatting {key}: {errors:?}");
    value.into_owned()
}

fn build(language: &str) -> FluentBundle<FluentResource> {
    let locale = language.parse().unwrap_or_default();
    let mut bundle = FluentBundle::new_concurrent(vec![locale]);
    // Isolation marks would show up as stray characters in AppKit labels.
    bundle.set_use_isolating(false);
    for source in catalog(SOURCE_LANGUAGE) {
        bundle.add_resource_overriding(resource(source));
    }
    if language != SOURCE_LANGUAGE {
        for source in catalog(language) {
            bundle.add_resource_overriding(resource(source));
        }
    }
    bundle
}

fn catalog(language: &str) -> &'static [&'static str] {
    CATALOGS
        .iter()
        .find(|(l, _)| *l == language)
        .map_or(&[], |(_, files)| files)
}

fn resource(source: &str) -> FluentResource {
    FluentResource::try_new(source.to_owned()).unwrap_or_else(|(resource, errors)| {
        debug_assert!(false, "invalid catalog: {errors:?}");
        resource
    })
}

/// Whether the language setting changed since launch.
pub(crate) fn restart_needed() -> bool {
    static AT_LAUNCH: OnceLock<Option<&'static str>> = OnceLock::new();
    *AT_LAUNCH.get_or_init(chosen_language) != chosen_language()
}

/// The language chosen in settings, or `None` to follow the system.
pub(crate) fn chosen_language() -> Option<&'static str> {
    let defaults = crate::defaults::store();
    // Only the app's own domain: a value from the global domain is the system setting.
    let domain = NSString::from_str(&crate::defaults::domain());
    let settings = defaults.persistentDomainForName(&domain)?;
    let list = settings.objectForKey(&NSString::from_str(APPLE_LANGUAGES))?;
    let list = list.downcast::<objc2_foundation::NSArray>().ok()?;
    let first = list.firstObject()?.downcast::<NSString>().ok()?;
    supported(&first.to_string())
}

/// Saves the language for the next launch (`None` follows the system), the same setting as
/// System Settings > General > Language & Region > Applications.
pub(crate) fn choose_language(language: Option<&str>) {
    let defaults = crate::defaults::store();
    let key = NSString::from_str(APPLE_LANGUAGES);
    match language {
        Some(code) => {
            let list = objc2_foundation::NSArray::from_retained_slice(&[NSString::from_str(code)]);
            // SAFETY: An NSArray of NSString is a valid property-list value.
            unsafe { defaults.setObject_forKey(Some(&list), &key) };
        }
        None => defaults.removeObjectForKey(&key),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use fluent_syntax::ast;

    use super::{CATALOGS, LANGUAGES, SOURCE_LANGUAGE, catalog, supported};

    /// Message ids with the variables each uses.
    fn messages(language: &str) -> Vec<(String, BTreeSet<String>)> {
        let mut found = Vec::new();
        for source in catalog(language) {
            let parsed = fluent_syntax::parser::parse(*source)
                .unwrap_or_else(|(_, errors)| panic!("{language}: {errors:?}"));
            for entry in parsed.body {
                if let ast::Entry::Message(message) = entry {
                    let mut variables = BTreeSet::new();
                    if let Some(pattern) = &message.value {
                        collect_variables(pattern, &mut variables);
                    }
                    found.push((message.id.name.to_owned(), variables));
                }
            }
        }
        found
    }

    fn collect_variables(pattern: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
        for element in &pattern.elements {
            if let ast::PatternElement::Placeable { expression } = element {
                collect_expression(expression, out);
            }
        }
    }

    fn collect_expression(expression: &ast::Expression<&str>, out: &mut BTreeSet<String>) {
        match expression {
            ast::Expression::Inline(inline) => collect_inline(inline, out),
            ast::Expression::Select { selector, variants } => {
                collect_inline(selector, out);
                for variant in variants {
                    collect_variables(&variant.value, out);
                }
            }
        }
    }

    fn collect_inline(inline: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
        match inline {
            ast::InlineExpression::VariableReference { id } => {
                out.insert(id.name.to_owned());
            }
            ast::InlineExpression::FunctionReference { arguments, .. } => {
                for argument in &arguments.positional {
                    collect_inline(argument, out);
                }
            }
            ast::InlineExpression::Placeable { expression } => collect_expression(expression, out),
            _ => {}
        }
    }

    #[test]
    fn every_language_has_a_catalog() {
        for (language, _) in LANGUAGES {
            assert!(
                CATALOGS.iter().any(|(l, _)| l == language),
                "no locales/{language}"
            );
        }
        assert_eq!(
            CATALOGS.len(),
            LANGUAGES.len(),
            "unexpected locale directory"
        );
    }

    #[test]
    fn catalogs_match_the_source() {
        let source = messages(SOURCE_LANGUAGE);
        let mut ids = BTreeSet::new();
        for (id, _) in &source {
            assert!(ids.insert(id.clone()), "duplicate message {id}");
        }
        for (language, _) in LANGUAGES.iter().filter(|(l, _)| *l != SOURCE_LANGUAGE) {
            let translated = messages(language);
            for (id, variables) in &source {
                let found = translated.iter().find(|(t, _)| t == id);
                let Some((_, theirs)) = found else {
                    panic!("{language} is missing {id}");
                };
                assert_eq!(theirs, variables, "{language}: variables of {id}");
            }
            for (id, _) in &translated {
                assert!(ids.contains(id), "{language} has unknown message {id}");
            }
        }
    }

    /// Every key looked up with `tr!` in the sources names a message in the source catalog.
    #[test]
    fn used_keys_exist() {
        let ids: BTreeSet<String> = messages(SOURCE_LANGUAGE)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir)
                .expect("readable source directory")
                .flatten()
            {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let code = std::fs::read_to_string(&path).expect("readable source");
                    for (index, _) in code.match_indices("tr!(\"") {
                        let before = code[..index].chars().next_back();
                        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        let rest = &code[index + 5..];
                        let key = &rest[..rest.find('"').unwrap_or(0)];
                        assert!(ids.contains(key), "{}: unknown key {key}", path.display());
                    }
                }
            }
        }
    }

    /// Each language's InfoPlist.strings (copied into its .lproj) has the source's keys.
    #[test]
    fn info_plist_strings_match_the_source() {
        let keys = |language: &str| -> Vec<String> {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("locales")
                .join(language)
                .join("InfoPlist.strings");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|_| panic!("missing {}", path.display()));
            text.lines()
                .filter_map(|line| line.trim().strip_prefix('"'))
                .filter_map(|line| line.split_once('"').map(|(key, _)| key.to_owned()))
                .collect()
        };
        let source = keys(SOURCE_LANGUAGE);
        for (language, _) in LANGUAGES {
            assert_eq!(keys(language), source, "{language}/InfoPlist.strings");
        }
    }

    #[test]
    fn maps_localization_codes() {
        assert_eq!(supported("ja"), Some("ja"));
        assert_eq!(supported("zh-Hant"), Some("zh-Hant"));
        assert_eq!(supported("pt_BR"), Some("pt-BR"));
        assert_eq!(supported("de-CH"), Some("de"));
        assert_eq!(supported("pt-PT"), None);
        assert_eq!(supported("ar"), None);
    }
}
