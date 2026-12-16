// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! セッションのワークスペースの判定と、タブの識別子の対応表。
//!
//! エージェントには内部のタブの値をそのまま渡さず、セッションごとに作った識別子（`t1`, `t2`, …）を渡す。
//! 識別子からタブを引くときは、必ずそのタブのワークスペースがセッションのワークスペースと同じかを確かめる。

use std::collections::HashMap;
use std::fmt;

/// ブラウザの中でタブを指す値（shell 側が決める。Web ビューのアドレスなど、タブが開いている間だけ一意なもの）
pub type TabKey = u64;

/// ワークスペースを跨ごうとした、または存在しないタブを指した
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeError {
    /// このセッションで渡していない識別子
    UnknownTab(String),
    /// タブがもう閉じている
    TabClosed(String),
    /// タブがセッションのワークスペースに属していない
    OutsideWorkspace(String),
}

impl fmt::Display for ScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTab(tab) => write!(f, "unknown tab \"{tab}\" (call list_tabs first)"),
            Self::TabClosed(tab) => write!(f, "tab \"{tab}\" has been closed"),
            // 別のワークスペースのタブがあることは伝えない（見えないものとして扱う）
            Self::OutsideWorkspace(tab) => write!(f, "unknown tab \"{tab}\""),
        }
    }
}

impl std::error::Error for ScopeError {}

/// 1 つのセッションが触れてよい範囲（ワークスペース）と、タブの識別子の対応表
#[derive(Debug)]
pub struct SessionScope {
    workspace: String,
    next: u32,
    by_handle: HashMap<String, TabKey>,
    by_key: HashMap<TabKey, String>,
}

impl SessionScope {
    pub fn new(workspace: impl Into<String>) -> Self {
        Self {
            workspace: workspace.into(),
            next: 0,
            by_handle: HashMap::new(),
            by_key: HashMap::new(),
        }
    }

    /// セッションのワークスペースの ID
    pub fn workspace(&self) -> &str {
        &self.workspace
    }

    /// タブがこのセッションのワークスペースに属するか（プライベートウィンドウのタブは None で、常に属さない）
    pub fn contains(&self, tab_workspace: Option<&str>) -> bool {
        tab_workspace == Some(self.workspace.as_str())
    }

    /// タブの識別子。初めて渡すタブなら新しく作る。
    /// ワークスペースが違うタブには作らない（None）
    pub fn handle_for(&mut self, key: TabKey, tab_workspace: Option<&str>) -> Option<String> {
        if !self.contains(tab_workspace) {
            return None;
        }
        if let Some(handle) = self.by_key.get(&key) {
            return Some(handle.clone());
        }
        self.next += 1;
        let handle = format!("t{}", self.next);
        self.by_handle.insert(handle.clone(), key);
        self.by_key.insert(key, handle.clone());
        Some(handle)
    }

    /// 識別子からタブを引く。`lookup` はタブの値からそのタブのワークスペースを返す
    /// （タブが閉じていれば None、プライベートウィンドウのタブなら Some(None)）
    pub fn resolve(
        &self,
        handle: &str,
        lookup: impl FnOnce(TabKey) -> Option<Option<String>>,
    ) -> Result<TabKey, ScopeError> {
        let key = *self
            .by_handle
            .get(handle)
            .ok_or_else(|| ScopeError::UnknownTab(handle.to_owned()))?;
        let tab_workspace = lookup(key).ok_or_else(|| ScopeError::TabClosed(handle.to_owned()))?;
        if self.contains(tab_workspace.as_deref()) {
            Ok(key)
        } else {
            Err(ScopeError::OutsideWorkspace(handle.to_owned()))
        }
    }

    /// 閉じたタブの識別子を忘れる
    pub fn forget(&mut self, key: TabKey) {
        if let Some(handle) = self.by_key.remove(&key) {
            self.by_handle.remove(&handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_only_for_own_workspace() {
        let mut scope = SessionScope::new("work");
        assert_eq!(
            scope.handle_for(1, Some("work")),
            Some("t1".to_owned()),
            "own tab"
        );
        assert_eq!(
            scope.handle_for(1, Some("work")),
            Some("t1".to_owned()),
            "same tab again"
        );
        assert_eq!(
            scope.handle_for(2, Some("personal")),
            None,
            "other workspace"
        );
        assert_eq!(scope.handle_for(3, None), None, "private window");
        assert_eq!(
            scope.handle_for(4, Some("work")),
            Some("t2".to_owned()),
            "next tab"
        );
    }

    #[test]
    fn resolve_rejects_tabs_that_left_the_workspace() {
        let mut scope = SessionScope::new("work");
        let handle = scope.handle_for(7, Some("work")).expect("own tab");
        assert_eq!(
            scope.resolve(&handle, |_| Some(Some("work".to_owned()))),
            Ok(7),
            "still in workspace"
        );
        assert_eq!(
            scope.resolve(&handle, |_| Some(Some("personal".to_owned()))),
            Err(ScopeError::OutsideWorkspace(handle.clone())),
            "moved to another workspace",
        );
        assert_eq!(
            scope.resolve(&handle, |_| Some(None)),
            Err(ScopeError::OutsideWorkspace(handle.clone())),
            "private window",
        );
        assert_eq!(
            scope.resolve(&handle, |_| None),
            Err(ScopeError::TabClosed(handle.clone())),
            "closed"
        );
        assert_eq!(
            scope.resolve("t99", |_| Some(Some("work".to_owned()))),
            Err(ScopeError::UnknownTab("t99".to_owned())),
            "never handed out",
        );
    }

    #[test]
    fn outside_workspace_error_does_not_reveal_the_tab() {
        let message = ScopeError::OutsideWorkspace("t1".to_owned()).to_string();
        assert!(!message.contains("workspace"), "message: {message}");
    }

    #[test]
    fn forget_drops_handle() {
        let mut scope = SessionScope::new("work");
        let handle = scope.handle_for(5, Some("work")).expect("own tab");
        scope.forget(5);
        assert_eq!(
            scope.resolve(&handle, |_| Some(Some("work".to_owned()))),
            Err(ScopeError::UnknownTab(handle)),
            "forgotten",
        );
    }
}
