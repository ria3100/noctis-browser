// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! スペースのターミナル。タブごとのターミナルとは別に、スペースごとに「+」でいくつでも持てる。
//!
//! シェルはスペースの作業フォルダ（`~/noctis/<スペース名>`（小文字のスネークケース））で起動し、アプリを終了するかスペースを消すまで動かし続ける。
//! 下部ターミナルの枠の上端の帯で、表示中のタブのターミナル（「このタブ」）とスペースのターミナルを切り替える。
//! スペースのターミナルを選んでいる間は、同じスペースのタブに切り替えても枠を開いたままにする。

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBezelStyle, NSButton, NSButtonType, NSControlSize, NSControlStateValueOff,
    NSControlStateValueOn, NSMenu, NSStackView, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSRect, NSString};

use super::WindowController;
use super::layout::PanelChange;
use crate::terminal::{self, TerminalView};
use crate::ui::is_same_object;

/// 切り替えの帯の高さ
pub(crate) const STRIP_HEIGHT: f64 = 24.0;

/// 帯のボタンの間隔
const STRIP_SPACING: f64 = 4.0;

/// スペースの作業フォルダを置くフォルダ（ホームの下）
const WORK_ROOT: &str = "noctis";

/// 一時プロファイルのときに作業フォルダを置くフォルダ（一時フォルダの下。利用者のホームに作らない）
const TEMPORARY_WORK_ROOT: &str = "noctis-spaces";

/// 帯の「このタブ」のボタンの tag（スペースのターミナルは 0 からの番号）
const TAB_TERMINAL_TAG: isize = -1;

/// スペース 1 つ分のターミナル
#[derive(Default)]
pub(crate) struct SpaceTerminals {
    /// 作った順
    views: Vec<Retained<TerminalView>>,
    /// 帯で選んでいるもの（None なら「このタブ」）
    selected: Option<usize>,
    /// 選んでいるものを枠に出しているか（枠を閉じると false。開き直すと選んでいたものを出す）
    open: bool,
}

/// スペースの作業フォルダ（作らない）
pub(crate) fn space_directory(id: &str, name: &str) -> Option<PathBuf> {
    let root = if crate::profile::is_temporary() {
        std::env::temp_dir().join(TEMPORARY_WORK_ROOT)
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join(WORK_ROOT)
    };
    Some(root.join(folder_name(id, name)))
}

/// スペース名をフォルダ名にする。macOS のファイルシステムは大文字と小文字を区別しないので、
/// 小文字のスネークケースにそろえる（文字と数字以外は `_` にし、続く `_` はまとめる。空なら ID）
fn folder_name(id: &str, name: &str) -> String {
    let mut folder = String::new();
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            // 単語の切れ目（MyWork の W）にも `_` を入れる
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

/// 作業フォルダに置く、エージェント向けの説明（AGENTS.md）。`{space}` はスペース名に置き換える（作業フォルダに置くファイルは英語にする）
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

/// Claude Code 向けの説明（CLAUDE.md）。中身は AGENTS.md を読み込む
const CLAUDE_TEMPLATE: &str = "\
@AGENTS.md

<!-- Add anything only Claude Code needs to know here -->
";

/// noctis の MCP サーバーの設定（.mcp.json）。鍵とプログラムの場所は、スペースのターミナルの環境変数から読む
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

/// Claude Code のフォルダの設定（.claude/settings.json）。.mcp.json の noctis を、起動のたびに確かめずに使う
const CLAUDE_SETTINGS_TEMPLATE: &str = r#"{
  "enabledMcpjsonServers": ["noctis"]
}
"#;

/// Antigravity（agy）のフォルダのプラグイン（.agents/plugins/noctis/plugin.json）。agy は .mcp.json を読まず、
/// フォルダの `.agents/plugins/` の下のプラグインを読み込む
const AGY_PLUGIN_TEMPLATE: &str = r#"{
  "name": "noctis",
  "displayName": "noctis",
  "description": "Read and operate the tabs of this space in the noctis web browser",
  "version": "1.0.0"
}
"#;

/// agy のプラグインの MCP サーバーの設定。agy は環境変数をそのまま MCP サーバーに渡すので、
/// 鍵（NOCTIS_AGENT_TOKEN など）はそのまま届き、中継のプログラムの場所はシェルで環境変数から読む
const AGY_MCP_TEMPLATE: &str = r#"{
  "mcpServers": {
    "noctis": {
      "command": "/bin/sh",
      "args": ["-c", "exec \"$NOCTIS_AGENT_BRIDGE\""]
    }
  }
}
"#;

/// 作業フォルダに、エージェント向けの説明と MCP の設定を置く（ないものだけ。利用者が書き換えたものは上書きしない）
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
            eprintln!("noctis: {file} のフォルダを作れませんでした: {error}");
            continue;
        }
        // 既にあれば何もしない（create_new は、あるときに失敗する）
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, contents.as_bytes()));
        if let Err(error) = written
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            eprintln!("noctis: {file} を作れませんでした: {error}");
        }
    }
}

/// 既にあるスペースの作業フォルダに、無いファイルを置く（起動したときに呼ぶ。作業フォルダは新しく作らない）
pub(crate) fn fill_space_folders() {
    for space in crate::space::all() {
        if let Some(dir) = space_directory(&space.id, &space.name)
            && dir.is_dir()
        {
            write_templates(&dir, &space.name);
        }
    }
}

/// スペースの作業フォルダを作り、無いファイルを置く。作業フォルダを返す（作れなければ None）
fn prepare_space_folder(space_id: &str) -> Option<PathBuf> {
    let name = crate::space::get(space_id).map_or_else(String::new, |s| s.name);
    let dir = space_directory(space_id, &name)?;
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!("noctis: スペースの作業フォルダを作れませんでした: {error}");
        return None;
    }
    write_templates(&dir, &name);
    Some(dir)
}

/// スペースの名前を変えた。作業フォルダがあれば、新しい名前に合わせて名前を変える
/// （新しい名前のフォルダが既にあれば変えない。動いているシェルはそのままフォルダについていく）
pub(crate) fn rename_space_directory(id: &str, old_name: &str, new_name: &str) {
    let (Some(old), Some(new)) = (space_directory(id, old_name), space_directory(id, new_name))
    else {
        return;
    };
    if old == new || !old.is_dir() || new.exists() {
        return;
    }
    if let Err(error) = std::fs::rename(&old, &new) {
        eprintln!("noctis: スペースの作業フォルダの名前を変えられませんでした: {error}");
    }
}

impl WindowController {
    /// 下部ターミナルのスペース（panel_tab のスペース。プライベートウィンドウなら None）
    fn terminal_space(&self) -> Option<String> {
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

    /// 枠に出すスペースのターミナル（いまのスペースで選んでいて、開いているもの）
    pub(crate) fn shown_space_terminal(&self) -> Option<Retained<TerminalView>> {
        let space = self.terminal_space()?;
        let terminals = self.ivars().space_terminals.borrow();
        let entry = terminals.get(&space)?;
        if !entry.open {
            return None;
        }
        entry.views.get(entry.selected?).cloned()
    }

    /// 「表示」>「ターミナル」で開く。スペースのターミナルを選んでいたら、それを出す
    pub(crate) fn reopen_space_terminal(&self) {
        if let Some(space) = self.terminal_space()
            && let Some(entry) = self.ivars().space_terminals.borrow_mut().get_mut(&space)
            && entry.selected.is_some()
        {
            entry.open = true;
        }
    }

    /// 枠を閉じる。スペースのターミナルを出していたら、閉じたことを覚えて true を返す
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

    /// タブのターミナルのシェルを、スペースのターミナルと同じく、スペースの作業フォルダで起動し、
    /// noctis につなぐ鍵の環境変数を渡すようにする（シェルを起動する前に呼ぶ。プライベートウィンドウは何もしない）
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

    /// 枠に `view` を出す。スペースのターミナルなら、作業フォルダに無いファイルを置く
    /// （消したファイルや、新しい版で増えたファイルを、開くたびに置き直す）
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

    /// スペースのターミナルのどれかで、中のプログラム（Claude Code など）が動いていると報告しているか
    pub(crate) fn space_terminals_working(&self, space_id: &str) -> bool {
        self.ivars()
            .space_terminals
            .borrow()
            .get(space_id)
            .is_some_and(|e| e.views.iter().any(|v| v.is_working()))
    }

    /// タブのものとスペースのもの、ウィンドウのすべてのターミナル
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

    /// 帯の「+」・「表示」>「スペースのターミナルを追加」。スペースの作業フォルダで新しいシェルを起動して出す
    pub(crate) fn new_space_terminal(&self) {
        let Some(space_id) = self.terminal_space() else {
            return;
        };
        let Some(panel) = self.ensure_terminal_panel() else {
            return;
        };
        let view = terminal::add_terminal_view(self.mtm(), &panel);
        if let Some(dir) = prepare_space_folder(&space_id) {
            view.set_working_directory(dir);
        }
        // 中で動かしたエージェントが noctis につなぐための鍵（作業フォルダの .mcp.json が参照する）
        if let Some(environment) = crate::agent::space_terminal_environment(&space_id) {
            view.set_environment(environment);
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

    /// 帯で選んだ。`index` が None なら表示中のタブのターミナル、そうでなければスペースの `index` 番目を出す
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

    /// 帯の右クリックの「ターミナルを閉じる」。スペースの `index` 番目のシェルを終了する
    pub(crate) fn close_space_terminal(&self, index: usize) {
        let view = self.terminal_space().and_then(|space| {
            self.ivars()
                .space_terminals
                .borrow()
                .get(&space)
                .and_then(|e| e.views.get(index).cloned())
        });
        if let Some(view) = view {
            view.destroy_surface();
            self.space_terminal_closed(&view);
        }
    }

    /// `view` のシェルが終了した。スペースのターミナルなら帯から外して true を返す
    /// （出していたなら、同じスペースのほかのターミナルか、表示中のタブのターミナルに切り替える）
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
        // 動いていたターミナルを閉じたら、見出しの丸を消す
        self.refresh_busy_dots();
        true
    }

    /// スペースを消した。そのスペースのターミナルのシェルを終了する（作業フォルダは消さない）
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

    /// 帯を作る（枠を作るときに 1 回呼ぶ。プライベートウィンドウはスペースがないので作らない）
    pub(crate) fn make_terminal_strip(&self, panel: &NSView) {
        if self.is_private() {
            return;
        }
        let strip = NSStackView::new(self.mtm());
        strip.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        strip.setSpacing(STRIP_SPACING);
        panel.addSubview(&strip);
        let _ = self.ivars().terminal_strip.set(strip);
        self.refresh_terminal_strip();
    }

    /// 帯を置く（`frame` は枠の中の位置）
    pub(crate) fn layout_terminal_strip(&self, frame: NSRect) -> bool {
        match self.ivars().terminal_strip.get() {
            Some(strip) => {
                strip.setFrame(frame);
                true
            }
            None => false,
        }
    }

    /// 帯のボタンを、いまのスペースのターミナルと選んでいるものに合わせて作り直す
    pub(crate) fn refresh_terminal_strip(&self) {
        let Some(strip) = self.ivars().terminal_strip.get() else {
            return;
        };
        for view in strip.arrangedSubviews() {
            strip.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let Some(space_id) = self.terminal_space() else {
            return;
        };
        let space_name = crate::space::get(&space_id).map_or_else(String::new, |s| s.name);
        let (count, selected) = self
            .ivars()
            .space_terminals
            .borrow()
            .get(&space_id)
            .map_or((0, None), |e| {
                (e.views.len(), e.selected.filter(|_| e.open))
            });
        let tab_button = self.strip_button("このタブ", TAB_TERMINAL_TAG, selected.is_none());
        tab_button.setToolTip(Some(&NSString::from_str("表示中のタブのターミナル")));
        strip.addArrangedSubview(&tab_button);
        let folder = space_directory(&space_id, &space_name);
        for index in 0..count {
            let title = if count > 1 {
                format!("{space_name} {}", index + 1)
            } else {
                space_name.clone()
            };
            let tag = isize::try_from(index).unwrap_or(isize::MAX);
            let button = self.strip_button(&title, tag, selected == Some(index));
            if let Some(folder) = &folder {
                button.setToolTip(Some(&NSString::from_str(&folder.display().to_string())));
            }
            // 右クリックで閉じる（シェルで exit しても閉じる）
            let menu = NSMenu::new(self.mtm());
            let item = crate::cocoa::menu_item(
                self.mtm(),
                "ターミナルを閉じる",
                Some(sel!(closeSpaceTerminal:)),
                "",
            );
            item.setTag(tag);
            crate::cocoa::TargetAction::set_target_action(&*item, self, sel!(closeSpaceTerminal:));
            menu.addItem(&item);
            // SAFETY: メニューはボタンが持ち続ける（項目の target はコントローラで、弱参照）
            unsafe { button.setMenu(Some(&menu)) };
            strip.addArrangedSubview(&button);
        }
        let add = crate::ui::symbol_button(
            self.mtm(),
            "plus",
            "スペースのターミナルを追加",
            self,
            sel!(newSpaceTerminal:),
        );
        add.setBezelStyle(NSBezelStyle::AccessoryBarAction);
        add.setBordered(true);
        add.setControlSize(NSControlSize::Small);
        add.setToolTip(Some(&NSString::from_str("スペースのターミナルを追加")));
        strip.addArrangedSubview(&add);
    }

    /// 帯の切り替えのボタン（押すと `selectTerminal:`、tag で何を出すかを見分ける）
    fn strip_button(&self, title: &str, tag: isize, on: bool) -> Retained<NSButton> {
        let button = crate::cocoa::button(self.mtm(), title, self, sel!(selectTerminal:));
        button.setBezelStyle(NSBezelStyle::AccessoryBar);
        button.setButtonType(NSButtonType::PushOnPushOff);
        button.setControlSize(NSControlSize::Small);
        button.setTag(tag);
        button.setState(if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        button
    }

    /// 帯のボタンの tag から、出すもの（None なら表示中のタブのターミナル）
    pub(crate) fn strip_selection(tag: isize) -> Option<usize> {
        usize::try_from(tag).ok()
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
