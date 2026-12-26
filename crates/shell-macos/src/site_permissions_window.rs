// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Changes the shown site permissions have to follow.

/// Called when permission records change (including after a prompt).
pub(crate) fn permissions_changed() {
    crate::swift_ui::settings::refresh_all();
}

pub(crate) fn spaces_changed() {
    crate::swift_ui::settings::refresh_all();
}
