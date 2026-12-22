// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The AppKit-independent part of the AI agent integration.
//!
//! A session is pinned to one space; [`scope::SessionScope`] rejects any
//! cross-space operation.

pub mod adapter;
pub mod instructions;
pub mod mcp;
pub mod scope;
pub mod tools;
pub mod transcript;
