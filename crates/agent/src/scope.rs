// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Per-session space scoping and tab handle mapping.
//!
//! Agents never see internal tab keys, only per-session handles (`t1`, `t2`, ...). Resolving a
//! handle always checks that the tab still belongs to the session's space.

use std::collections::HashMap;
use std::fmt;

/// Shell-defined tab identifier, unique only while the tab is open (e.g. the web view's address).
pub type TabKey = u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeError {
    UnknownTab(String),
    TabClosed(String),
    OutsideSpace(String),
}

impl fmt::Display for ScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTab(tab) => write!(f, "unknown tab \"{tab}\" (call list_tabs first)"),
            Self::TabClosed(tab) => write!(f, "tab \"{tab}\" has been closed"),
            // Do not reveal that the tab exists in another space.
            Self::OutsideSpace(tab) => write!(f, "unknown tab \"{tab}\""),
        }
    }
}

impl std::error::Error for ScopeError {}

/// The space a session may touch, plus its tab handle mapping.
#[derive(Debug)]
pub struct SessionScope {
    space: String,
    next: u32,
    by_handle: HashMap<String, TabKey>,
    by_key: HashMap<TabKey, String>,
}

impl SessionScope {
    pub fn new(space: impl Into<String>) -> Self {
        Self {
            space: space.into(),
            next: 0,
            by_handle: HashMap::new(),
            by_key: HashMap::new(),
        }
    }

    pub fn space(&self) -> &str {
        &self.space
    }

    /// Private-window tabs have no space (`None`) and never belong.
    pub fn contains(&self, tab_space: Option<&str>) -> bool {
        tab_space == Some(self.space.as_str())
    }

    /// Returns the tab's handle, creating one on first use; `None` for tabs outside the space.
    pub fn handle_for(&mut self, key: TabKey, tab_space: Option<&str>) -> Option<String> {
        if !self.contains(tab_space) {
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

    /// `lookup` returns the tab's space: `None` if the tab is closed, `Some(None)` for a
    /// private-window tab.
    pub fn resolve(
        &self,
        handle: &str,
        lookup: impl FnOnce(TabKey) -> Option<Option<String>>,
    ) -> Result<TabKey, ScopeError> {
        let key = *self
            .by_handle
            .get(handle)
            .ok_or_else(|| ScopeError::UnknownTab(handle.to_owned()))?;
        let tab_space = lookup(key).ok_or_else(|| ScopeError::TabClosed(handle.to_owned()))?;
        if self.contains(tab_space.as_deref()) {
            Ok(key)
        } else {
            Err(ScopeError::OutsideSpace(handle.to_owned()))
        }
    }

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
    fn handles_only_for_own_space() {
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
        assert_eq!(scope.handle_for(2, Some("personal")), None, "other space");
        assert_eq!(scope.handle_for(3, None), None, "private window");
        assert_eq!(
            scope.handle_for(4, Some("work")),
            Some("t2".to_owned()),
            "next tab"
        );
    }

    #[test]
    fn resolve_rejects_tabs_that_left_the_space() {
        let mut scope = SessionScope::new("work");
        let handle = scope.handle_for(7, Some("work")).expect("own tab");
        assert_eq!(
            scope.resolve(&handle, |_| Some(Some("work".to_owned()))),
            Ok(7),
            "still in space"
        );
        assert_eq!(
            scope.resolve(&handle, |_| Some(Some("personal".to_owned()))),
            Err(ScopeError::OutsideSpace(handle.clone())),
            "moved to another space",
        );
        assert_eq!(
            scope.resolve(&handle, |_| Some(None)),
            Err(ScopeError::OutsideSpace(handle.clone())),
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
    fn outside_space_error_does_not_reveal_the_tab() {
        let message = ScopeError::OutsideSpace("t1".to_owned()).to_string();
        assert!(!message.contains("space"), "message: {message}");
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
