// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import DesignSystem

private var gallery: GalleryWindowController?

/// Opens the design system's gallery, which is for development and not localized.
@_cdecl("noctis_ui_show_gallery")
public func noctisUIShowGallery() {
    let controller = gallery ?? GalleryWindowController()
    gallery = controller
    controller.window?.center()
    controller.window?.orderFrontRegardless()
}
