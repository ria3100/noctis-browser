// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import DesignSystem

private var gallery: GalleryWindowController?

/// Opens the design system's gallery, which is for development and not localized.
@_cdecl("noctis_ui_show_gallery")
public func noctisUIShowGallery(_ json: UnsafePointer<UInt8>?, _ len: Int) {
    guard let glass = decode(WindowGlassValues.self, json, len) else { return }
    let controller = gallery ?? GalleryWindowController(windowGlass: WindowGlassLook(glass))
    gallery = controller
    controller.window?.center()
    controller.window?.orderFrontRegardless()
}

extension WindowGlassLook {
    /// The values the browser's own windows use, from Rust.
    init(_ values: WindowGlassValues) {
        self.init(light: Theme(values.light), dark: Theme(values.dark))
    }
}

private extension WindowGlassLook.Theme {
    init(_ theme: WindowGlassTheme) {
        self.init(
            active: WindowGlassLook.State(theme.active),
            inactive: WindowGlassLook.State(theme.inactive),
            opaqueWhite: theme.opaqueWhite
        )
    }
}

private extension WindowGlassLook.State {
    init(_ state: WindowGlassState) {
        self.init(layer: state.layer, increasedContrastLayer: state.increasedContrastLayer, panel: state.panel)
    }
}
