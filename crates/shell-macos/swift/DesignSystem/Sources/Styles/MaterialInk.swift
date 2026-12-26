// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Blends text and symbols with the material behind them as AppKit's vibrant labels and images do,
/// so they are as dark (in the light theme) or as light (in the dark theme) as theirs. Not for
/// floating glass, whose secondary text has its own color.
private struct MaterialInk: ViewModifier {
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        content.blendMode(scheme == .dark ? .plusLighter : .plusDarker)
    }
}

/// Blends text and symbols with the window's glass as `MaterialInk` does, except in dark: there
/// blending turns secondary text over a light background as white as the text beside it.
private struct WindowGlassInk: ViewModifier {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colorSchemeContrast) private var contrast

    func body(content: Content) -> some View {
        if scheme == .dark, contrast == .standard { content } else { content.materialInk() }
    }
}

public extension View {
    func materialInk() -> some View {
        modifier(MaterialInk())
    }

    /// For `ColorRole.secondaryTextOnGlass`.
    func windowGlassInk() -> some View {
        modifier(WindowGlassInk())
    }
}
