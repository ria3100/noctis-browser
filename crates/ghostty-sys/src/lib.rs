// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! libghostty（Ghostty の埋め込み用 C API、include/ghostty.h）への FFI。
//!
//! bindings.rs は Ghostty v1.4.0 の ghostty.h から bindgen で生成したもの:
//!
//! ```sh
//! bindgen include/ghostty.h --allowlist-function 'ghostty_.*' --allowlist-type 'ghostty_.*' \
//!   --allowlist-var 'GHOSTTY_.*' --no-layout-tests --default-enum-style consts \
//!   --no-prepend-enum-name --no-doc-comments --use-core -o bindings.rs -- -DGHOSTTY_STATIC
//! ```

#![allow(
    non_camel_case_types,
    non_upper_case_globals,
    non_snake_case,
    dead_code
)]
#![allow(clippy::all)]

include!("bindings.rs");

/// シェル統合・terminfo の場所（ビルド時の libghostty の share/ghostty）
pub const RESOURCES_DIR: &str = env!("NOCTIS_GHOSTTY_RESOURCES_DIR");
