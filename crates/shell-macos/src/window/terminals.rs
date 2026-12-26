// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The bottom panel's terminals: any number per space (via "+") and window.
//!
//! Shells start in the space's working folder (`~/.noctis/<profile key>/<space key>`) and keep
//! running, also while another space is shown, until they exit, the window closes, the app quits or
//! the space is deleted. The strip atop the panel switches between the current space's terminals;
//! each space keeps which one is selected and whether the panel is open, whatever the tab.

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};

use super::WindowController;
use super::layout::PanelChange;
use crate::session::SavedPanelTerminal;
use crate::space::SpaceId;
use crate::terminal::{self, TerminalView};
use crate::ui::is_same_object;
use noctis_agent::instructions::ABOUT_HEADING;
use noctis_core::terminal_panel::{Opening, Panel};

#[derive(Default)]
pub(crate) struct Terminals {
    pub(super) views: Vec<Retained<TerminalView>>,
    /// The selection among `views` and whether the panel shows it.
    pub(super) panel: Panel,
}

/// AGENTS.md for agents, up to its "About this space" heading; `{space}` is replaced with the space
/// name. Files in the working folder are in English.
const AGENTS_TEMPLATE: &str = "\
# {space} space

This folder is the working folder of the \"{space}\" space in the Noctis web browser.
You were started from a terminal inside Noctis (the terminal at the bottom of the Noctis window).

## Environment

- macOS. The shell is the user's default shell.
- This folder is the working area for this space. Put your output (notes, research, scripts) here.
- Do not touch the folders of other spaces (the other folders under ~/.noctis/).

## Browser

- When you are connected to the Noctis MCP server (`noctis`; configured in .mcp.json for Claude Code
  and in .agents/plugins/noctis/ for Antigravity), you can read and operate the tabs of this space.
  Use list_tabs to list the tabs, page_snapshot / page_text to read a page, and click / type / navigate to operate it.
- The server name depends on the agent: `noctis` in Claude Code (tools such as `mcp__noctis__list_tabs`),
  and `noctis_noctis` in Antigravity, which joins the plugin name and the server name (tools such as `noctis_noctis/list_tabs`).
- The connection key is passed in the environment variables of the Noctis terminal. It does not connect from terminals outside Noctis.
- You can only operate the tabs of this space. History, bookmarks and cookies belong to the space's
  profile, which other spaces can share, so search_history and list_bookmarks can return pages from them.
- Always ask the user before anything that cannot be undone, such as signing in, buying, or submitting a form.

";

/// AGENTS.md after its "About this space" heading.
const ABOUT_TEMPLATE: &str = "

<!-- Describe the purpose of this space, the sites you often use, and any rules here -->
";

const CLAUDE_TEMPLATE: &str = "\
@AGENTS.md

<!-- Add anything only Claude Code needs to know here -->
";

/// .mcp.json; the token and bridge path come from the terminal's environment variables.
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

/// .claude/settings.json: enables the Noctis server from .mcp.json without a prompt on every launch.
const CLAUDE_SETTINGS_TEMPLATE: &str = r#"{
  "enabledMcpjsonServers": ["noctis"]
}
"#;

/// agy plugin (.agents/plugins/noctis/plugin.json); agy ignores .mcp.json and loads plugins from
/// the folder's `.agents/plugins/`.
const AGY_PLUGIN_TEMPLATE: &str = r#"{
  "name": "noctis",
  "displayName": "Noctis",
  "description": "Read and operate the tabs of this space in the Noctis web browser",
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

fn agents_md(space_name: &str) -> String {
    format!(
        "{}{ABOUT_HEADING}{ABOUT_TEMPLATE}",
        AGENTS_TEMPLATE.replace("{space}", space_name)
    )
}

/// Writes the agent docs and MCP config into the working folder, only where missing; user edits are never overwritten.
fn write_templates(dir: &std::path::Path, space_name: &str) {
    let agents = agents_md(space_name);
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
        if let Some(dir) = crate::space::working_folder(&space.id)
            && dir.is_dir()
        {
            write_templates(&dir, &space.name);
        }
    }
}

/// Creates the space's working folder and adds missing template files.
pub(crate) fn prepare_space_folder(space_id: &SpaceId) -> Option<PathBuf> {
    let space = crate::space::get(space_id)?;
    let dir = crate::space::working_folder(space_id)?;
    crate::space::secure_working_root();
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!("noctis: could not create the space's work folder: {error}");
        return None;
    }
    write_templates(&dir, &space.name);
    Some(dir)
}

impl WindowController {
    /// Drops terminal text waiting to be shown (from the last session) in this window.
    pub(crate) fn forget_terminal_text(&self) {
        for entry in self.ivars().terminals.borrow().values() {
            for view in &entry.views {
                view.forget_pending_text();
            }
        }
    }

    /// The current space, whose terminals the panel shows; `None` for private windows.
    pub(super) fn terminal_space(&self) -> Option<SpaceId> {
        if self.is_private() {
            return None;
        }
        Some(self.current_space().unwrap_or_else(crate::space::first_id))
    }

    /// The terminal to show in the panel: selected in the current space and open.
    pub(crate) fn shown_terminal(&self) -> Option<Retained<TerminalView>> {
        if !super::settings::terminal_enabled() {
            return None;
        }
        let space = self.terminal_space()?;
        let terminals = self.ivars().terminals.borrow();
        let entry = terminals.get(&space)?;
        entry
            .views
            .get(entry.panel.shown(entry.views.len())?)
            .cloned()
    }

    /// View > Terminal: shows the current space's selected terminal, or starts one.
    pub(crate) fn show_terminal(&self) {
        let Some(space) = self.terminal_space() else {
            return;
        };
        if !super::settings::terminal_enabled() {
            return;
        }
        let opening = self
            .ivars()
            .terminals
            .borrow()
            .get(&space)
            .map_or(Opening::Start, |e| e.panel.opening(e.views.len()));
        match opening {
            Opening::Show(index) => self.select_terminal(index),
            Opening::Start => self.new_terminal(),
        }
    }

    /// Remembers that the current space's terminal panel was closed.
    pub(crate) fn remember_terminal_hidden(&self) {
        if let Some(space) = self.terminal_space()
            && let Some(entry) = self.ivars().terminals.borrow_mut().get_mut(&space)
        {
            entry.panel = entry.panel.hide();
        }
    }

    /// Called when `view` is shown in the panel; restores missing working folder
    /// files (deleted ones or newly added templates) every time.
    pub(crate) fn terminal_presented(&self, view: &TerminalView) {
        let Some(space) = self.terminal_space() else {
            return;
        };
        let owned = self
            .ivars()
            .terminals
            .borrow()
            .get(&space)
            .is_some_and(|e| e.views.iter().any(|v| is_same_object(&**v, view)));
        if owned {
            prepare_space_folder(&space);
        }
    }

    /// Whether a program in any of the space's terminals (e.g. Claude Code) reports it is working.
    pub(crate) fn terminals_working(&self, space_id: &SpaceId) -> bool {
        self.ivars()
            .terminals
            .borrow()
            .get(space_id)
            .is_some_and(|e| e.views.iter().any(|v| v.is_working()))
    }

    /// Strip "+" and Develop > New Terminal: starts a new shell in the space folder and shows it.
    pub(crate) fn new_terminal(&self) {
        self.new_terminal_with(None);
    }

    /// Whether a terminal can be opened in this window now.
    pub(crate) fn can_open_terminal(&self) -> bool {
        super::settings::terminal_enabled() && self.terminal_space().is_some()
    }

    /// Like new_terminal, typing `command` and Return into the new shell.
    pub(crate) fn run_in_new_terminal(&self, command: &str) {
        self.new_terminal_with(Some(command));
    }

    fn new_terminal_with(&self, command: Option<&str>) {
        self.open_new_terminal(command, None);
    }

    /// Develop > Recently Closed Terminals: reopens one in the current space.
    pub(crate) fn reopen_closed_terminal(&self, closed: u64) {
        if self.can_open_terminal()
            && let Some(restore) = crate::terminal_restore::take_closed(closed)
        {
            self.open_new_terminal(None, Some(restore));
        }
    }

    /// A terminal created for `space_id`, not started yet.
    fn make_terminal(&self, space_id: &SpaceId) -> Option<Retained<TerminalView>> {
        let panel = self.ensure_terminal_panel()?;
        let view = terminal::add_terminal_view(self.mtm(), &panel);
        if let Some(dir) = prepare_space_folder(space_id) {
            view.set_working_directory(dir);
        }
        // Token for agents run inside to connect to Noctis (referenced by the folder's .mcp.json).
        if let Some(environment) = crate::agent::terminal_environment(space_id) {
            view.set_environment(environment);
        }
        Some(view)
    }

    /// Adds the terminals saved at the last quit to the strip, without starting them, with
    /// the selection and open state saved with them.
    /// While "Use terminal" is off, lists them in Recently Closed Terminals instead, as turning it
    /// off does.
    pub(crate) fn restore_terminals(&self, saved: &[SavedPanelTerminal], open: &[SpaceId]) {
        let enabled = super::settings::terminal_enabled();
        let mut selected = std::collections::HashMap::new();
        for terminal in saved {
            let space = &terminal.space;
            if crate::space::get(space).is_none() {
                continue;
            }
            if !enabled {
                crate::terminal_restore::remember_restored(&terminal.terminal, Some(space));
                continue;
            }
            let Some(view) = self.make_terminal(space) else {
                continue;
            };
            view.set_restore(crate::terminal_restore::load(
                &terminal.terminal,
                Some(space),
            ));
            let mut terminals = self.ivars().terminals.borrow_mut();
            let entry = terminals.entry(space.clone()).or_default();
            if terminal.selected {
                selected.insert(space.clone(), entry.views.len());
            }
            entry.views.push(view);
        }
        for (space, entry) in self.ivars().terminals.borrow_mut().iter_mut() {
            entry.panel = Panel::restored(
                entry.views.len(),
                selected.get(space).copied(),
                open.contains(space),
            );
        }
    }

    /// The terminals' content, only while saving at quit.
    pub(crate) fn saved_terminals(&self) -> Vec<SavedPanelTerminal> {
        if !crate::terminal_restore::capturing() {
            return Vec::new();
        }
        let terminals = self.ivars().terminals.borrow();
        terminals
            .iter()
            .flat_map(|(space, entry)| {
                entry
                    .views
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, view)| {
                        Some(SavedPanelTerminal {
                            space: space.clone(),
                            terminal: crate::terminal_restore::save(view, Some(space))?,
                            selected: entry.panel.selected == Some(index),
                        })
                    })
            })
            .collect()
    }

    /// The spaces whose terminal this window shows when it is their turn.
    pub(crate) fn open_terminal_spaces(&self) -> Vec<SpaceId> {
        self.ivars()
            .terminals
            .borrow()
            .iter()
            .filter(|(_, entry)| entry.panel.shown(entry.views.len()).is_some())
            .map(|(space, _)| space.clone())
            .collect()
    }

    fn open_new_terminal(
        &self,
        command: Option<&str>,
        restore: Option<crate::terminal_restore::Restore>,
    ) {
        if !self.can_open_terminal() {
            return;
        }
        let Some(space_id) = self.terminal_space() else {
            return;
        };
        let Some(view) = self.make_terminal(&space_id) else {
            return;
        };
        if let Some(command) = command {
            view.set_initial_input(&format!("{command}\n"));
        }
        if let Some(restore) = restore {
            view.set_restore(restore);
        }
        {
            let mut terminals = self.ivars().terminals.borrow_mut();
            let entry = terminals.entry(space_id).or_default();
            entry.views.push(view.clone());
            entry.panel = Panel::select(entry.views.len() - 1);
        }
        self.present_terminal(&view, PanelChange::User);
    }

    /// Shows `space` and its `index`-th terminal.
    pub(super) fn show_terminal_of(&self, space: &SpaceId, index: usize) {
        if self.current_space().as_ref() != Some(space) {
            self.switch_space(space);
        }
        self.select_terminal(index);
    }

    /// Shows the current space's `index`-th terminal.
    pub(crate) fn select_terminal(&self, index: usize) {
        let Some(space) = self.terminal_space() else {
            return;
        };
        let view = {
            let mut terminals = self.ivars().terminals.borrow_mut();
            let Some(entry) = terminals.get_mut(&space) else {
                return;
            };
            let Some(view) = entry.views.get(index).cloned() else {
                return;
            };
            entry.panel = Panel::select(index);
            view
        };
        self.present_terminal(&view, PanelChange::User);
    }

    /// The current space's `index`-th terminal.
    pub(super) fn terminal_with_id(&self, id: u64) -> Option<Retained<TerminalView>> {
        let space = self.terminal_space()?;
        self.ivars()
            .terminals
            .borrow()
            .get(&space)
            .and_then(|e| e.views.iter().find(|v| v.id() == id).cloned())
    }

    /// Strip context menu "Close Terminal": ends `view`'s shell if it is still in the strip.
    pub(crate) fn close_terminal(&self, view: &TerminalView) {
        let owner = self
            .ivars()
            .terminals
            .borrow()
            .iter()
            .find(|(_, e)| e.views.iter().any(|v| is_same_object(&**v, view)))
            .map(|(space, _)| space.clone());
        if let Some(space) = owner {
            crate::terminal_restore::remember_closed(view, Some(&space));
            view.destroy_surface();
            self.terminal_closed(view);
        }
    }

    /// Called when `view`'s shell exits: removes it from the strip. If it was shown, switches to
    /// another terminal of the space, or closes the panel after the last one.
    pub(crate) fn terminal_closed(&self, view: &TerminalView) {
        let next = {
            let mut terminals = self.ivars().terminals.borrow_mut();
            let Some((entry, index)) = terminals.values_mut().find_map(|entry| {
                let index = entry
                    .views
                    .iter()
                    .position(|v| is_same_object(&**v, view))?;
                Some((entry, index))
            }) else {
                return;
            };
            entry.views.remove(index);
            entry.panel = entry.panel.removed(index, entry.views.len());
            entry
                .panel
                .shown(entry.views.len())
                .and_then(|i| entry.views.get(i).cloned())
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
                None => self.close_terminal_panel(true),
            }
        }
        self.refresh_terminal_strip();
        // Clear the busy dot if a working terminal was closed.
        self.refresh_busy_dots();
        crate::app::save_all_sessions();
    }

    /// Lists this window's terminals in Recently Closed Terminals as the window closes (not for
    /// private windows, nor while quitting, which saves them for the next launch).
    pub(crate) fn remember_terminals_on_close(&self) {
        if self.is_private() || crate::app::TERMINATING.with(std::cell::Cell::get) {
            return;
        }
        for (space, entry) in self.ivars().terminals.borrow().iter() {
            for view in entry.views.iter().filter(|v| v.has_surface()) {
                crate::terminal_restore::remember_closed(view, Some(space));
            }
        }
    }

    /// "Use terminal" turned off: ends every shell of this window and lists them in Recently
    /// Closed Terminals.
    pub(crate) fn end_terminals(&self) {
        if self.ivars().terminal_visible.get() {
            self.close_terminal_panel(false);
        }
        let entries = self.ivars().terminals.take();
        for (space, entry) in &entries {
            for view in &entry.views {
                if !self.is_private() {
                    crate::terminal_restore::remember_closed(view, Some(space));
                }
                view.destroy_surface();
                view.removeFromSuperview();
            }
        }
        self.ivars().terminal_view.replace(None);
        self.refresh_terminal_strip();
        self.refresh_busy_dots();
    }

    /// Space deleted: ends its terminal shells; the working folder is kept.
    pub(crate) fn discard_terminals(&self, space_id: &SpaceId) {
        let Some(entry) = self.ivars().terminals.borrow_mut().remove(space_id) else {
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
    #[test]
    fn an_untouched_agents_md_tells_the_side_panel_nothing() {
        let md = super::agents_md("Work");
        assert!(md.contains("\n## About this space\n"));
        assert_eq!(noctis_agent::instructions::about_section(&md), None);
    }
}
