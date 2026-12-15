// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 保存するプロファイルか、終了すると消える一時プロファイルか。
//!
//! 環境変数 `NOCTIS_TEMPORARY_PROFILE` を付けて起動すると一時プロファイルになり、
//! Cookie・履歴・ブックマーク・タブ・通知の許可をどれもディスクに保存しない（動作確認用）。

use std::sync::LazyLock;

static TEMPORARY: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("NOCTIS_TEMPORARY_PROFILE").is_some());

/// 一時プロファイルで動いているか（起動時に一度だけ読む）
pub(crate) fn is_temporary() -> bool {
    *TEMPORARY
}
