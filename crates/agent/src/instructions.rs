// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The instructions given to the agents of the side panel: a short common part and the
//! "About this space" section the user wrote in the space's AGENTS.md.

use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;

/// The heading of the section in AGENTS.md that describes the space.
pub const ABOUT_HEADING: &str = "## About this space";

/// The most characters of the section passed on.
pub const ABOUT_LIMIT: usize = 8_000;

/// The most bytes of AGENTS.md read; a section starting further down is not found.
const READ_LIMIT: u64 = 256 * 1024;

/// What the user wrote under [`ABOUT_HEADING`], without HTML comments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub text: String,
    /// Cut at [`ABOUT_LIMIT`] characters.
    pub truncated: bool,
}

/// The section of `markdown` under [`ABOUT_HEADING`], up to the next heading of the same or a
/// higher level (lines in code blocks are not headings). `None` when there is no such heading or
/// the section holds nothing but comments and blank lines.
pub fn about_section(markdown: &str) -> Option<About> {
    let mut lines = markdown.lines();
    let mut fence: Option<Fence> = None;
    loop {
        let line = lines.next()?;
        if let Some(open) = fence {
            if open.closes(line) {
                fence = None;
            }
        } else if let Some(open) = Fence::opens(line) {
            fence = Some(open);
        } else if line.trim() == ABOUT_HEADING {
            break;
        }
    }
    let mut body = Vec::new();
    fence = None;
    for line in lines {
        if let Some(open) = fence {
            if open.closes(line) {
                fence = None;
            }
        } else if let Some(open) = Fence::opens(line) {
            fence = Some(open);
        } else if heading_level(line).is_some_and(|level| level <= 2) {
            break;
        }
        body.push(line);
    }
    let text = without_comments(&body.join("\n"));
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let truncated = text.chars().count() > ABOUT_LIMIT;
    let mut text: String = text.chars().take(ABOUT_LIMIT).collect();
    if let Some(open) = unclosed_fence(&text) {
        // Keeps whatever follows the section out of the code block.
        text.push('\n');
        text.push_str(&open);
    }
    Some(About { text, truncated })
}

/// Reads the section from the AGENTS.md at `path`; `None` when it is missing, not a regular file
/// or unreadable.
pub fn read_about(path: &Path) -> Option<About> {
    // Checked before opening, which blocks on a FIFO.
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(READ_LIMIT).read_to_end(&mut bytes).ok()?;
    about_section(&String::from_utf8_lossy(&bytes))
}

/// What a conversation is given when it starts, kept with it so a resumed conversation gets the
/// same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instructions {
    /// Appended to the agent's system prompt.
    pub system: String,
    /// The "About this space" part, for subagents.
    pub about: Option<String>,
}

impl Instructions {
    pub fn new(space: &str, about: Option<&About>, terminal: bool) -> Self {
        Self {
            system: system_prompt(space, about, terminal),
            about: about.map(about_prompt),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::json!({ "system": self.system, "about": self.about }).to_string()
    }

    pub fn from_json(text: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        Some(Self {
            system: value["system"].as_str()?.to_owned(),
            about: value["about"].as_str().map(str::to_owned),
        })
    }
}

/// The system prompt for a conversation in the space named `space`. `terminal` is whether the
/// window has a terminal to suggest.
pub fn system_prompt(space: &str, about: Option<&About>, terminal: bool) -> String {
    let mut lines = vec![
        "You are the assistant in the side panel of Noctis, a web browser for macOS.".to_owned(),
        format!("You are working in the space {}.", quoted(space)),
        String::new(),
        "- Answer in the language the user writes in. Be brief: the panel is narrow, so prefer \
         short paragraphs and lists to wide tables."
            .to_owned(),
        "- When the user says \"this page\" or \"this tab\" without attaching one, use list_tabs \
         and take the tab marked visible_to_user. Ask if it is still unclear."
            .to_owned(),
        "- When you answer from a page, say which page it came from.".to_owned(),
    ];
    let mut files = "- You have no shell and cannot read or edit the user's files; the Noctis \
                     tools can only upload files from the space's working folder and save their \
                     own output there."
        .to_owned();
    if terminal {
        files.push_str(
            " If a task needs more than that, suggest the terminal at the bottom of the window.",
        );
    }
    lines.push(files);
    lines.push(
        "- Ask the user before anything that cannot be undone, such as buying, sending, or \
         deleting, unless they already asked for exactly that."
            .to_owned(),
    );
    let mut prompt = lines.join("\n");
    if let Some(about) = about {
        prompt.push_str("\n\n");
        prompt.push_str(&about_prompt(about));
    }
    prompt
}

/// The "About this space" part alone, also given to subagents.
pub fn about_prompt(about: &About) -> String {
    let mut prompt = format!(
        "{ABOUT_HEADING}\nThe user wrote the following about this space. Follow it unless the \
         user's message says otherwise.\n"
    );
    if about.truncated {
        let _ = writeln!(
            prompt,
            "(Only the first {ABOUT_LIMIT} characters are included; the rest was cut off.)"
        );
    }
    prompt.push('\n');
    prompt.push_str(&about.text);
    prompt
}

/// `name` in double quotes on one line, with quotes and backslashes escaped.
fn quoted(name: &str) -> String {
    let flat: String = name
        .chars()
        .map(|c| {
            if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
                ' '
            } else {
                c
            }
        })
        .collect();
    serde_json::Value::String(flat.trim().to_owned()).to_string()
}

/// The level of an ATX heading line (`#` to `######` followed by a space or the line's end).
fn heading_level(line: &str) -> Option<usize> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let level = rest.len() - rest.trim_start_matches('#').len();
    let after = &rest[level..];
    ((1..=6).contains(&level) && (after.is_empty() || after.starts_with([' ', '\t'])))
        .then_some(level)
}

/// An open code fence: its character and length.
#[derive(Debug, Clone, Copy)]
struct Fence {
    marker: char,
    length: usize,
}

impl Fence {
    fn opens(line: &str) -> Option<Self> {
        let rest = line.trim_start_matches(' ');
        if line.len() - rest.len() > 3 {
            return None;
        }
        let marker = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
        let length = rest.len() - rest.trim_start_matches(marker).len();
        // A backtick fence's info string can't contain backticks.
        let info = &rest[length..];
        (length >= 3 && !(marker == '`' && info.contains('`'))).then_some(Self { marker, length })
    }

    fn closes(self, line: &str) -> bool {
        let rest = line.trim_start_matches(' ');
        if line.len() - rest.len() > 3 {
            return false;
        }
        let length = rest.len() - rest.trim_start_matches(self.marker).len();
        length >= self.length && rest[length..].trim().is_empty()
    }
}

/// The fence left open at the end of `text`, as the line that closes it.
fn unclosed_fence(text: &str) -> Option<String> {
    let mut fence: Option<Fence> = None;
    for line in text.lines() {
        match fence {
            Some(open) if open.closes(line) => fence = None,
            Some(_) => {}
            None => fence = Fence::opens(line),
        }
    }
    fence.map(|open| open.marker.to_string().repeat(open.length))
}

/// `text` without `<!-- … -->` comments; an unclosed comment runs to the end.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start + 4..].find("-->") {
            Some(end) => rest = &rest[start + 4 + end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(text: &str) -> Option<String> {
        about_section(text).map(|a| a.text)
    }

    #[test]
    fn the_section_runs_to_the_next_heading_of_its_level_or_higher() {
        let md = "# Space\n\n## About this space\n\nUse English.\n\n### Sites\n\n- example.com\n\n\
                  ## Other\n\nNot this.\n";
        assert_eq!(
            about(md).as_deref(),
            Some("Use English.\n\n### Sites\n\n- example.com")
        );
        let md = "## About this space\nA\n# Top\nB";
        assert_eq!(about(md).as_deref(), Some("A"));
    }

    #[test]
    fn hashes_in_code_blocks_are_not_headings() {
        let md = "```\n## About this space\n```\n## About this space\nRun:\n```sh\n# comment\n## \
                  not a heading\n```\nDone.\n## Next\n";
        assert_eq!(
            about(md).as_deref(),
            Some("Run:\n```sh\n# comment\n## not a heading\n```\nDone.")
        );
    }

    #[test]
    fn comments_and_blank_sections_leave_nothing() {
        let template = "# S space\n\n## About this space\n\n<!-- Describe the purpose of this space \
                        -->\n";
        assert_eq!(about_section(template), None);
        assert_eq!(about_section("## About this space\n\n  \n## Next\nx"), None);
        assert_eq!(about_section("# No such heading\ntext"), None);
        assert_eq!(about_section(""), None);
        assert_eq!(
            about("## About this space\nKeep <!-- not\nthis --> short.\n<!-- open").as_deref(),
            Some("Keep  short.")
        );
    }

    #[test]
    fn long_sections_are_cut_between_characters_and_say_so() {
        let md = format!("## About this space\n{}", "あ".repeat(ABOUT_LIMIT + 10));
        let section = about_section(&md).unwrap();
        assert!(section.truncated);
        assert_eq!(section.text.chars().count(), ABOUT_LIMIT);
        assert!(system_prompt("S", Some(&section), true).contains("cut off"));
        let short = about_section("## About this space\nshort").unwrap();
        assert!(!short.truncated);
        assert!(!system_prompt("S", Some(&short), true).contains("cut off"));
    }

    #[test]
    fn a_fence_left_open_by_the_cut_is_closed() {
        let md = format!("## About this space\n````\n{}", "x".repeat(ABOUT_LIMIT));
        let text = about_section(&md).unwrap().text;
        assert!(text.ends_with("\n````"));
    }

    #[test]
    fn the_prompt_names_the_space_on_one_line_and_adds_the_section_only_when_written() {
        let plain = system_prompt("Work \"A\"\n## Injected", None, true);
        assert!(plain.contains(r#"You are working in the space "Work \"A\" ## Injected"."#));
        assert!(!plain.contains(ABOUT_HEADING));
        assert!(plain.contains("suggest the terminal"));
        assert!(!system_prompt("S", None, false).contains("terminal"));
        let about = About {
            text: "No forms.".into(),
            truncated: false,
        };
        let prompt = system_prompt("S", Some(&about), true);
        assert!(prompt.ends_with(&format!(
            "{ABOUT_HEADING}\nThe user wrote the following about this space. Follow it unless \
             the user's message says otherwise.\n\nNo forms."
        )));
    }

    #[test]
    fn instructions_survive_being_saved() {
        let about = About {
            text: "No forms.".into(),
            truncated: false,
        };
        for given in [
            Instructions::new("S", Some(&about), true),
            Instructions::new("S", None, false),
        ] {
            assert_eq!(Instructions::from_json(&given.to_json()), Some(given));
        }
        assert_eq!(Instructions::from_json("{}"), None);
    }

    #[test]
    fn reading_skips_missing_files_and_folders() {
        let dir = std::env::temp_dir().join(format!("noctis-about-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read_about(&dir.join("missing.md")), None);
        assert_eq!(read_about(&dir), None);
        let file = dir.join("AGENTS.md");
        std::fs::write(&file, "## About this space\nHi").unwrap();
        assert_eq!(read_about(&file).map(|a| a.text).as_deref(), Some("Hi"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
