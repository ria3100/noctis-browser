// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Images kept for swipes to pages whose own image WebKit discarded. Nothing is kept.

use objc2_web_kit::WKWebView;

use super::Event;

pub(super) fn notify(_web_view: &WKWebView, _event: &Event) {}

pub(super) fn forget_all() {}
