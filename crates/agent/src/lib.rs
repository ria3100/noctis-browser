// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! AI エージェント統合（Agent Integration Layer）のうち、AppKit に頼らない部分。
//!
//! - `adapter`: エージェント（Claude Code・agy）ごとの違いを吸収するアダプタ
//! - `mcp`: エージェントから届く MCP（JSON-RPC）の解釈と、返答の組み立て
//! - `tools`: エージェントに渡すツールの定義と、確認が要るかどうかの分類
//! - `transcript`: チャットの履歴（画面に出し、保存するもの）
//! - `scope`: セッションのワークスペースの判定と、タブの識別子の対応表
//!
//! 1 つのセッションは 1 つのワークスペースに固定する。ワークスペースを跨ぐ操作は
//! [`scope::SessionScope`] がすべて拒否する。

pub mod adapter;
pub mod mcp;
pub mod scope;
pub mod tools;
pub mod transcript;
