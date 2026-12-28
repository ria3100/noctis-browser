// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Blends text and symbols with the material behind them as AppKit's vibrant labels and images do,
/// so they are as dark (in the light theme) or as light (in the dark theme) as theirs. Not for
/// secondary text on floating glass or on the window's glass, which has colors of its own.
private struct MaterialInk: ViewModifier {
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        content.blendMode(scheme == .dark ? .plusLighter : .plusDarker)
    }
}

public extension View {
    func materialInk() -> some View {
        modifier(MaterialInk())
    }
}
