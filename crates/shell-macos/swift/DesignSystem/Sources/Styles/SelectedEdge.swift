// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

private struct SelectedEdge<S: Shape>: ViewModifier {
    let shape: S
    let isShown: Bool
    @Environment(\.selectedFillHasEdge) private var hasEdge

    func body(content: Content) -> some View {
        content.overlay {
            if isShown, hasEdge { shape.stroke(Fill.border, lineWidth: 2).clipShape(shape).allowsHitTesting(false) }
        }
    }
}

nonisolated extension EnvironmentValues {
    /// Whether `Fill.selected` is too close to `Fill.hover` to tell them apart by strength. It has
    /// an edge then, and the hover fill does not go on top of it.
    public var selectedFillHasEdge: Bool { colorScheme == .dark && colorSchemeContrast == .increased }
}

public extension View {
    /// For the ground of what is selected, current or pressed, over `Fill.selected`: an edge in dark
    /// with Increase Contrast, where the fill cannot be stronger without hiding the text on it.
    func selectedEdge(in shape: some Shape, isShown: Bool = true) -> some View {
        modifier(SelectedEdge(shape: shape, isShown: isShown))
    }
}
