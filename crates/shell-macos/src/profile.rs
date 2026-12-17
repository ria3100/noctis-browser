// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Persistent or temporary profile.
//!
//! Launching with `NOCTIS_TEMPORARY_PROFILE` set keeps cookies, history, bookmarks, tabs
//! and notification permissions off disk (for testing).

use std::sync::LazyLock;

static TEMPORARY: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("NOCTIS_TEMPORARY_PROFILE").is_some());

/// Read once at startup.
pub(crate) fn is_temporary() -> bool {
    *TEMPORARY
}
