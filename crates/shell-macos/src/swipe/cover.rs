// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Taking WebKit's swipe cover off once the page has drawn. WebKit removes it itself.

use objc2_web_kit::WKWebView;

use super::Event;

pub(super) fn notify(_web_view: &WKWebView, _event: &Event) {}
