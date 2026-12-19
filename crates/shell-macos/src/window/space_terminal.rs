// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Space terminals: any number per space (via "+"), separate from per-tab terminals.
//!
//! Shells start in the space's working folder (`~/noctis/<space name in lower snake case>`) and keep
//! running until the app quits or the space is deleted. The strip atop the bottom terminal panel
//! switches between the active tab's terminal ("Page") and the space terminals; while a space
//! terminal is selected, the panel stays open when switching tabs within the space.

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};

use super::WindowController;
use super::layout::PanelChange;
use crate::terminal::{self, TerminalView};
use crate::ui::is_same_object;

const WORK_ROOT: &str = "noctis";

/// Under the temp folder, so the temporary profile never writes to the user's home.
const TEMPORARY_WORK_ROOT: &str = "noctis-spaces";

#[derive(Default)]
pub(crate) struct SpaceTerminals {
    pub(super) views: Vec<Retained<TerminalView>>,
    /// Selected in the strip; `None` means "Page" (the active tab's terminal).
    pub(super) selected: Option<usize>,
    /// Whether the selection is shown; closing the panel clears it, reopening shows the selection again.
    pub(super) open: bool,
}

pub(crate) fn space_directory(id: &str, name: &str) -> Option<PathBuf> {
    let root = if crate::profile::is_temporary() {
        std::env::temp_dir().join(TEMPORARY_WORK_ROOT)
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join(WORK_ROOT)
    };
    Some(root.join(folder_name(id, name)))
}

/// Space name to folder name in lower snake case, since macOS file systems are case-insensitive.
/// Non-alphanumerics become a single `_`; an empty result falls back to the ID.
fn folder_name(id: &str, name: &str) -> String {
    let mut folder = String::new();
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            // Also split at word boundaries (the W in MyWork).
            if c.is_uppercase() && previous_lower && !folder.ends_with('_') {
                folder.push('_');
            }
            folder.extend(c.to_lowercase());
            previous_lower = c.is_lowercase() || c.is_numeric();
        } else {
            if !folder.is_empty() && !folder.ends_with('_') {
                folder.push('_');
            }
            previous_lower = false;
        }
    }
    let folder = folder.trim_end_matches('_');
    if folder.is_empty() {
        id.to_lowercase()
    } else {
        folder.to_owned()
    }
}

/// AGENTS.md for agents; `{space}` is replaced with the space name. Files in the working folder are in English.
const AGENTS_TEMPLATE: &str = "\
# {space} space

This folder is the working folder of the \"{space}\" space in the noctis web browser.
You were started from a terminal inside noctis (the terminal at the bottom of the noctis window).

## Environment

- macOS. The shell is the user's default shell.
- This folder is the working area for this space. Put your output (notes, research, scripts) here.
- Do not touch the folders of other spaces (the other folders under ~/noctis/).

## Browser

- When you are connected to the noctis MCP server (`noctis`; configured in .mcp.json for Claude Code
  and in .agents/plugins/noctis/ for Antigravity), you can read and operate the tabs of this space.
  Use list_tabs to list the tabs, page_snapshot / page_text to read a page, and click / type / navigate to operate it.
- The server name depends on the agent: `noctis` in Claude Code (tools such as `mcp__noctis__list_tabs`),
  and `noctis_noctis` in Antigravity, which joins the plugin name and the server name (tools such as `noctis_noctis/list_tabs`).
- The connection key is passed in the environment variables of the noctis terminal. It does not connect from terminals outside noctis.
- You can only operate the tabs of this space.
- Always ask the user before anything that cannot be undone, such as signing in, buying, or submitting a form.

## About this space

<!-- Describe the purpose of this space, the sites you often use, and any rules here -->
";

const CLAUDE_TEMPLATE: &str = "\
@AGENTS.md

<!-- Add anything only Claude Code needs to know here -->
";

/// .mcp.json; the token and bridge path come from the space terminal's environment variables.
const MCP_TEMPLATE: &str = r#"{
  "mcpServers": {
    "noctis": {
      "command": "${NOCTIS_AGENT_BRIDGE}",
      "env": {
        "NOCTIS_AGENT_SOCKET": "${NOCTIS_AGENT_SOCKET}",
        "NOCTIS_AGENT_TOKEN": "${NOCTIS_AGENT_TOKEN}"
      }
    }
  }
}
"#;

/// .claude/settings.json: enables the noctis server from .mcp.json without a prompt on every launch.
const CLAUDE_SETTINGS_TEMPLATE: &str = r#"{
  "enabledMcpjsonServers": ["noctis"]
}
"#;

/// agy plugin (.agents/plugins/noctis/plugin.json); agy ignores .mcp.json and loads plugins from
/// the folder's `.agents/plugins/`.
const AGY_PLUGIN_TEMPLATE: &str = r#"{
  "name": "noctis",
  "displayName": "noctis",
  "description": "Read and operate the tabs of this space in the noctis web browser",
  "version": "1.0.0"
}
"#;

/// MCP config for the agy plugin. agy passes its environment to MCP servers as is, so the token
/// arrives directly and the shell reads the bridge path from the environment.
const AGY_MCP_TEMPLATE: &str = r#"{
  "mcpServers": {
    "noctis": {
      "command": "/bin/sh",
      "args": ["-c", "exec \"$NOCTIS_AGENT_BRIDGE\""]
    }
  }
}
"#;

/// Writes the agent docs and MCP config into the working folder, only where missing; user edits are never overwritten.
fn write_templates(dir: &std::path::Path, space_name: &str) {
    let agents = AGENTS_TEMPLATE.replace("{space}", space_name);
    for (file, contents) in [
        ("AGENTS.md", agents.as_str()),
        ("CLAUDE.md", CLAUDE_TEMPLATE),
        (".mcp.json", MCP_TEMPLATE),
        (".claude/settings.json", CLAUDE_SETTINGS_TEMPLATE),
        (".agents/plugins/noctis/plugin.json", AGY_PLUGIN_TEMPLATE),
        (".agents/plugins/noctis/mcp_config.json", AGY_MCP_TEMPLATE),
    ] {
        let path = dir.join(file);
        if let Some(parent) = path.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            eprintln!("noctis: could not create the folder of {file}: {error}");
            continue;
        }
        // `create_new` fails if the file exists.
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, contents.as_bytes()));
        if let Err(error) = written
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            eprintln!("noctis: could not create {file}: {error}");
        }
    }
}

/// Called at launch: adds missing files to existing space folders without creating new folders.
pub(crate) fn fill_space_folders() {
    for space in crate::space::all() {
        if let Some(dir) = space_directory(&space.id, &space.name)
            && dir.is_dir()
        {
            write_templates(&dir, &space.name);
        }
    }
}

fn prepare_space_folder(space_id: &str) -> Option<PathBuf> {
    let name = crate::space::get(space_id).map_or_else(String::new, |s| s.name);
    let dir = space_directory(space_id, &name)?;
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!("noctis: could not create the space's work folder: {error}");
        return None;
    }
    write_templates(&dir, &name);
    Some(dir)
}

/// Renames the working folder to match a renamed space, unless the target already exists.
/// Running shells follow the folder.
pub(crate) fn rename_space_directory(id: &str, old_name: &str, new_name: &str) {
    let (Some(old), Some(new)) = (space_directory(id, old_name), space_directory(id, new_name))
    else {
        return;
    };
    if old == new || !old.is_dir() || new.exists() {
        return;
    }
    if let Err(error) = std::fs::rename(&old, &new) {
        eprintln!("noctis: could not rename the space's work folder: {error}");
    }
}

impl WindowController {
    /// Drops terminal text waiting to be shown (from the last session) in this window.
    pub(crate) fn forget_terminal_text(&self) {
        for tab in self.ivars().tabs.borrow_mut().iter_mut() {
            if let Some(restore) = &mut tab.terminal_restore {
                restore.text.clear();
            }
            if let Some(view) = &tab.terminal {
                view.forget_pending_text();
            }
        }
        for entry in self.ivars().space_terminals.borrow().values() {
            for view in &entry.views {
                view.forget_pending_text();
            }
        }
    }

    /// The space of `panel_tab`; `None` for private windows.
    pub(super) fn terminal_space(&self) -> Option<String> {
        if self.is_private() {
            return None;
        }
        let owner = self.panel_tab()?;
        let space = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == owner)
            .and_then(|t| t.space.clone());
        Some(space.unwrap_or_else(crate::space::first_id))
    }

    /// The space terminal to show in the panel: selected in the current space and open.
    pub(crate) fn shown_space_terminal(&self) -> Option<Retained<TerminalView>> {
        let space = self.terminal_space()?;
        let terminals = self.ivars().space_terminals.borrow();
        let entry = terminals.get(&space)?;
        if !entry.open {
            return None;
        }
        entry.views.get(entry.selected?).cloned()
    }

    /// View > Terminal: shows the selected space terminal, if any.
    pub(crate) fn reopen_space_terminal(&self) {
        if let Some(space) = self.terminal_space()
            && let Some(entry) = self.ivars().space_terminals.borrow_mut().get_mut(&space)
            && entry.selected.is_some()
        {
            entry.open = true;
        }
    }

    /// Returns true (and remembers it was closed) if a space terminal was shown.
    pub(crate) fn hide_space_terminal(&self) -> bool {
        let Some(space) = self.terminal_space() else {
            return false;
        };
        let mut terminals = self.ivars().space_terminals.borrow_mut();
        match terminals.get_mut(&space) {
            Some(entry) if entry.open && entry.selected.is_some() => {
                entry.open = false;
                true
            }
            _ => false,
        }
    }

    /// Makes a tab terminal's shell start in the space folder with the noctis connection environment,
    /// like space terminals. Call before the shell starts; does nothing in private windows.
    pub(crate) fn prepare_tab_terminal(&self, view: &TerminalView) {
        let Some(space) = self.terminal_space() else {
            return;
        };
        if let Some(dir) = prepare_space_folder(&space) {
            view.set_working_directory(dir);
        }
        if let Some(environment) = crate::agent::space_terminal_environment(&space) {
            view.set_environment(environment);
        }
    }

    /// Called when `view` is shown in the panel; for space terminals, restores missing working folder
    /// files (deleted ones or newly added templates) every time.
    pub(crate) fn space_terminal_presented(&self, view: &TerminalView) {
        let Some(space) = self.terminal_space() else {
            return;
        };
        let owned = self
            .ivars()
            .space_terminals
            .borrow()
            .get(&space)
            .is_some_and(|e| e.views.iter().any(|v| is_same_object(&**v, view)));
        if owned {
            prepare_space_folder(&space);
        }
    }

    /// Whether a program in any space terminal (e.g. Claude Code) reports it is working.
    pub(crate) fn space_terminals_working(&self, space_id: &str) -> bool {
        self.ivars()
            .space_terminals
            .borrow()
            .get(space_id)
            .is_some_and(|e| e.views.iter().any(|v| v.is_working()))
    }

    pub(crate) fn all_terminal_views(&self) -> Vec<Retained<TerminalView>> {
        let ivars = self.ivars();
        let mut views: Vec<_> = ivars
            .tabs
            .borrow()
            .iter()
            .filter_map(|t| t.terminal.clone())
            .collect();
        for entry in ivars.space_terminals.borrow().values() {
            views.extend(entry.views.iter().cloned());
        }
        views
    }

    /// Strip "+" and View > Add Space Terminal: starts a new shell in the space folder and shows it.
    pub(crate) fn new_space_terminal(&self) {
        self.new_space_terminal_with(None);
    }

    /// Whether a space terminal can be opened in this window now.
    pub(crate) fn can_open_space_terminal(&self) -> bool {
        super::settings::terminal_enabled() && self.terminal_space().is_some()
    }

    /// Like new_space_terminal, typing `command` and Return into the new shell.
    pub(crate) fn run_in_new_space_terminal(&self, command: &str) {
        self.new_space_terminal_with(Some(command));
    }

    fn new_space_terminal_with(&self, command: Option<&str>) {
        self.open_new_space_terminal(command, None);
    }

    /// Develop > Recently Closed Terminals: reopens one as a space terminal.
    pub(crate) fn reopen_closed_terminal(&self, index: usize) {
        if self.can_open_space_terminal()
            && let Some(restore) = crate::terminal_restore::take_closed(index)
        {
            self.open_new_space_terminal(None, Some(restore));
        }
    }

    /// A space terminal created for `space_id`, not started yet.
    fn make_space_terminal(&self, space_id: &str) -> Option<Retained<TerminalView>> {
        let panel = self.ensure_terminal_panel()?;
        let view = terminal::add_terminal_view(self.mtm(), &panel);
        if let Some(dir) = prepare_space_folder(space_id) {
            view.set_working_directory(dir);
        }
        // Token for agents run inside to connect to noctis (referenced by the folder's .mcp.json).
        if let Some(environment) = crate::agent::space_terminal_environment(space_id) {
            view.set_environment(environment);
        }
        Some(view)
    }

    /// Adds a space terminal saved at the last quit to the strip, without showing it.
    pub(crate) fn restore_space_terminal(
        &self,
        space_id: &str,
        restore: crate::terminal_restore::Restore,
    ) {
        if crate::space::get(space_id).is_none() {
            return;
        }
        let Some(view) = self.make_space_terminal(space_id) else {
            return;
        };
        view.set_restore(restore);
        let mut terminals = self.ivars().space_terminals.borrow_mut();
        let entry = terminals.entry(space_id.to_owned()).or_default();
        entry.views.push(view);
        entry.selected = Some(entry.views.len() - 1);
    }

    /// Space terminals' content, only while saving at quit.
    pub(crate) fn saved_space_terminals(&self) -> Vec<(String, crate::session::SavedTerminal)> {
        if !crate::terminal_restore::capturing() {
            return Vec::new();
        }
        let terminals = self.ivars().space_terminals.borrow();
        terminals
            .iter()
            .flat_map(|(space, entry)| {
                entry.views.iter().filter_map(move |view| {
                    crate::terminal_restore::save(view).map(|saved| (space.clone(), saved))
                })
            })
            .collect()
    }

    fn open_new_space_terminal(
        &self,
        command: Option<&str>,
        restore: Option<crate::terminal_restore::Restore>,
    ) {
        let Some(space_id) = self.terminal_space() else {
            return;
        };
        let Some(view) = self.make_space_terminal(&space_id) else {
            return;
        };
        if let Some(command) = command {
            view.set_initial_input(&format!("{command}\n"));
        }
        if let Some(restore) = restore {
            view.set_restore(restore);
        }
        {
            let mut terminals = self.ivars().space_terminals.borrow_mut();
            let entry = terminals.entry(space_id).or_default();
            entry.views.push(view.clone());
            entry.selected = Some(entry.views.len() - 1);
            entry.open = true;
        }
        self.present_terminal(&view, PanelChange::User);
    }

    /// Strip selection: `None` shows the active tab's terminal, otherwise the space's `index`-th one.
    pub(crate) fn select_terminal(&self, index: Option<usize>) {
        let Some(space) = self.terminal_space() else {
            return;
        };
        let view = {
            let mut terminals = self.ivars().space_terminals.borrow_mut();
            let entry = terminals.entry(space).or_default();
            let view = index.and_then(|i| entry.views.get(i).cloned());
            entry.selected = view.is_some().then_some(index).flatten();
            entry.open = view.is_some();
            view
        };
        match view {
            Some(view) => self.present_terminal(&view, PanelChange::User),
            None => self.show_terminal(),
        }
    }

    /// Strip context menu "Close Terminal": ends the space's `index`-th shell.
    pub(crate) fn close_space_terminal(&self, index: usize) {
        let view = self.terminal_space().and_then(|space| {
            self.ivars()
                .space_terminals
                .borrow()
                .get(&space)
                .and_then(|e| e.views.get(index).cloned())
        });
        if let Some(view) = view {
            crate::terminal_restore::remember_closed(&view);
            view.destroy_surface();
            self.space_terminal_closed(&view);
        }
    }

    /// Called when `view`'s shell exits. For space terminals, removes it from the strip and returns true;
    /// if it was shown, switches to another terminal of the space or to the active tab's terminal.
    pub(crate) fn space_terminal_closed(&self, view: &TerminalView) -> bool {
        let next = {
            let mut terminals = self.ivars().space_terminals.borrow_mut();
            let Some((entry, index)) = terminals.values_mut().find_map(|entry| {
                let index = entry
                    .views
                    .iter()
                    .position(|v| is_same_object(&**v, view))?;
                Some((entry, index))
            }) else {
                return false;
            };
            entry.views.remove(index);
            entry.selected = match entry.selected {
                Some(selected) if selected > index => Some(selected - 1),
                Some(selected) if selected == index => {
                    (!entry.views.is_empty()).then(|| index.min(entry.views.len() - 1))
                }
                other => other,
            };
            if entry.selected.is_none() {
                entry.open = false;
            }
            entry.selected.and_then(|i| entry.views.get(i).cloned())
        };
        view.removeFromSuperview();
        let shown = self
            .ivars()
            .terminal_view
            .borrow()
            .as_ref()
            .is_some_and(|v| is_same_object(&**v, view));
        if shown {
            self.ivars().terminal_view.replace(None);
            match next {
                Some(next) => self.present_terminal(&next, PanelChange::User),
                None if self.panel_tab_terminal_open() => self.show_terminal(),
                None => self.close_terminal_panel(true),
            }
        }
        self.refresh_terminal_strip();
        // Clear the busy dot if a working terminal was closed.
        self.refresh_busy_dots();
        true
    }

    /// Space deleted: ends its terminal shells; the working folder is kept.
    pub(crate) fn discard_space_terminals(&self, space_id: &str) {
        let Some(entry) = self.ivars().space_terminals.borrow_mut().remove(space_id) else {
            return;
        };
        for view in &entry.views {
            view.destroy_surface();
            view.removeFromSuperview();
            let mut shown = self.ivars().terminal_view.borrow_mut();
            if shown
                .as_ref()
                .is_some_and(|s| is_same_object(&**s, &**view))
            {
                *shown = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::folder_name;

    #[test]
    fn folder_name_is_lower_snake_case() {
        assert_eq!(folder_name("id", "Personal"), "personal");
        assert_eq!(folder_name("id", "My Work"), "my_work");
        assert_eq!(folder_name("id", "MyWork"), "my_work");
        assert_eq!(
            folder_name("id", "  Side-Project / 2026 "),
            "side_project_2026"
        );
        assert_eq!(folder_name("id", ".hidden"), "hidden");
        assert_eq!(folder_name("id", "仕事"), "仕事");
        assert_eq!(folder_name("ABC-1", "///"), "abc-1");
    }
}
